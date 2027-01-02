//! Running a YIR module, so a lowering can be checked against the interpreter before a back end
//! exists (part 16 §16.1, YEV-CMP-01).
//!
//! This is not the language's semantics: it is the reference the lowering is measured against.
//! The interpreter that runs the tree is the definition of what a program means, and every case
//! produces the same output through both or the lowering has a defect (part 16 §16.3,
//! YEV-CMP-05). When the native back end arrives it takes this evaluator's place, and the
//! comparison stays the same test.

use crate::source::Source;
use crate::yir::{validate, BlockId, Constant, Function, Inst, Module, Op, Type, ValueId};
use std::io::Write;

/// A value a YIR program computes.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A 64-bit integer.
    Int(i64),
    /// A 64-bit float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// Nothing.
    Unit,
    /// A UTF-8 text.
    Str(String),
    /// A handle on a file this run opened: the position the run keeps the file at.
    File(u64),
    /// A tuple: its values, in order.
    Tuple(Vec<Value>),
    /// The numbers between two bounds, exclusive at the top.
    Range(i64, i64),
    /// A function value: the function it names, its type, and the copies it captured.
    Closure {
        ty: Type,
        name: String,
        captures: std::sync::Arc<Vec<Value>>,
    },
    /// A set: its type, and its values in the order they were first written, each value once.
    Set {
        ty: Type,
        entries: std::sync::Arc<Vec<Value>>,
    },
    /// A map: its type, and its keys and values in the order the keys were first written.
    Map {
        ty: Type,
        entries: std::sync::Arc<Vec<(Value, Value)>>,
    },
    /// A list: storage holding values of one type in order. The module never changes storage it has
    /// handed out, so a list can be shared and copied as the handle it is.
    List(std::sync::Arc<Vec<Value>>),
    /// An optional that is there.
    Some(Box<Value>),
    /// An optional that is not there.
    None,
    /// A struct: its name and its fields, in order.
    Struct(String, Vec<(String, Value)>),
    /// A case of an enum: the enum's name, the case's name and the case's fields.
    Case {
        enumeration: String,
        case: String,
        fields: Vec<Value>,
    },
    /// A task: the identity the run gave it. The handle says which task, not where its frames are,
    /// because a task started here runs to completion inside its `spawn` (`docs/ydi.md`).
    Task(u64),
}

impl Value {
    /// The type of the value.
    pub fn ty(&self) -> Type {
        match self {
            Value::Int(_) => Type::I64,
            Value::Float(_) => Type::F64,
            Value::Bool(_) => Type::Bool,
            Value::Unit => Type::Unit,
            Value::Str(_) => Type::String,
            Value::File(_) => Type::File,
            Value::Tuple(items) => Type::Tuple(items.iter().map(Value::ty).collect()),
            Value::List(items) => {
                Type::List(Box::new(items.first().map(Value::ty).unwrap_or(Type::Unit)))
            }
            Value::Range(..) => Type::Range,
            Value::Map { ty, .. } => ty.clone(),
            Value::Set { ty, .. } => ty.clone(),
            Value::Closure { ty, .. } => ty.clone(),
            Value::Some(inner) => Type::Optional(Box::new(inner.ty())),
            Value::None => Type::Optional(Box::new(Type::Unit)),
            Value::Struct(name, _) => Type::Struct(name.clone()),
            Value::Case { enumeration, .. } => Type::Enum(enumeration.clone()),
            // A task's result is the result of the function it starts, and this evaluator reaches
            // `spawn` of a function that returns `Unit` only, so the type is the one such a handle
            // can have.
            Value::Task(_) => Type::Task(Box::new(Type::Unit)),
        }
    }

    /// The value as the program prints it.
    ///
    /// This is the language's own rendering, not a second one: a run is compared with the
    /// interpreter by what a program prints (part 16 §16.3), so the two must be one definition.
    pub fn written(&self) -> String {
        self.as_language_value().to_display_string()
    }

    /// The value as the language holds it.
    fn as_language_value(&self) -> crate::value::Value {
        match self {
            Value::Int(value) => crate::value::Value::Int(i128::from(*value)),
            Value::Float(value) => crate::value::Value::Float(*value),
            Value::Bool(value) => crate::value::Value::Bool(*value),
            Value::Unit => crate::value::Value::Unit,
            Value::Tuple(items) => {
                crate::value::Value::Tuple(items.iter().map(Value::as_language_value).collect())
            }
            Value::List(items) => {
                crate::value::Value::List(items.iter().map(Value::as_language_value).collect())
            }
            Value::Closure { name, .. } => {
                unreachable!("validated: a function value is never printed, and `{name}` is not")
            }
            Value::Task(identity) => {
                unreachable!("validated: a task is never printed, and `{identity}` is not")
            }
            Value::Set { entries, .. } => {
                crate::value::Value::Set(crate::value::SetValue::from_values(
                    entries.iter().map(Value::as_language_value).collect(),
                ))
            }
            Value::Map { entries, .. } => {
                crate::value::Value::Map(crate::value::MapValue::from_entries(
                    entries
                        .iter()
                        .map(|(key, value)| (key.as_language_value(), value.as_language_value()))
                        .collect(),
                ))
            }
            Value::Range(from, to) => crate::value::Value::Range {
                from: i128::from(*from),
                to: i128::from(*to),
            },
            Value::Some(inner) => crate::value::Value::Some(Box::new(inner.as_language_value())),
            Value::None => crate::value::Value::None,
            Value::Str(value) => crate::value::Value::Str(value.clone()),
            Value::File(handle) => crate::value::Value::File(*handle),
            Value::Case { case, fields, .. } => crate::value::Value::Enum {
                case: case.clone(),
                fields: fields.iter().map(Value::as_language_value).collect(),
            },
            Value::Struct(name, fields) => crate::value::Value::Struct {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|(field, value)| (field.clone(), value.as_language_value()))
                    .collect(),
            },
        }
    }
}

/// Whether two values are the same value: a map is equal to another map that holds the same entries,
/// whatever order they were written in (part 07 §7.2), and every other value is equal to the one it
/// is.
fn equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Set { entries: one, .. }, Value::Set { entries: other, .. }) => {
            one.len() == other.len()
                && one
                    .iter()
                    .all(|value| other.iter().any(|theirs| equal(value, theirs)))
        }
        (Value::Map { entries: one, .. }, Value::Map { entries: other, .. }) => {
            one.len() == other.len()
                && one.iter().all(|(key, value)| match lookup(other, key) {
                    Some(theirs) => equal(value, theirs),
                    None => false,
                })
        }
        _ => left == right,
    }
}

/// The value a key holds in a map's entries, when it holds one.
fn lookup<'a>(entries: &'a [(Value, Value)], key: &Value) -> Option<&'a Value> {
    entries
        .iter()
        .find(|(other, _)| equal(other, key))
        .map(|(_, value)| value)
}

/// Why a YIR program could not be run to the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The code of the fault.
    pub code: &'static str,
    /// What happened, as one sentence: what stopped the run.
    pub message: String,
    /// The calls that led to it, innermost first, when the fault is a report a program asked for
    /// rather than a rule the module broke (part 12 §12.8). A module does not punctuate its own
    /// reports: it hands the sentence and the calls to the one renderer both paths use, so a
    /// report reads the same whichever path made it.
    pub frames: Vec<crate::diagnostic::Frame>,
}

impl Fault {
    /// The fault as one line of text: the sentence, then the calls that led to it.
    pub fn report(&self) -> String {
        crate::diagnostic::render_report(&self.message, &self.frames)
    }
}

/// Every fault a run raises, with the sentence that states the condition it reports.
///
/// These are what only a run can find: a module that is not a YIR module is refused by the
/// validator before the evaluator sees it, so the rules the evaluator relies on do not appear here.
pub const FAULTS: &[(&str, &str)] = &[
    (
        "YEV5011",
        "a run names a function the module does not declare",
    ),
    (
        "YEV5012",
        "a run gives the entry the arguments its parameters take",
    ),
    (
        "YEV5013",
        "a run divides by zero or takes a remainder by zero, and neither is a value",
    ),
    (
        "YEV5014",
        "a run executes more instructions than a run may execute",
    ),
    (
        "YEV5015",
        "a run writes what the program printed, and the output could not be written",
    ),
    (
        "YEV5018",
        "a field is read from the case the value is, and this run read another",
    ),
    (
        "YEV5019",
        "a run reaches a trap, which is a path the program says it does not take",
    ),
    (
        "YEV5020",
        "a run computes an integer outside the range Int64 has",
    ),
    (
        "YEV5021",
        "a run converts a number the type it asks for cannot hold",
    ),
    ("YEV5022", "a run reads the value of a `none`"),
    // The sentence is the interpreter's own (part 08 §8.4), word for word, because the condition is
    // one condition: the same program stops in both layers with the same words and each layer's
    // own number. `outside` fills the three positions in.
    (
        "YEV5023",
        "{what} has {length} values, and this reads position {position}",
    ),
    // The interpreter's sentence for the same condition, word for word (part 07 §7.2): the same
    // program stops in both layers with the same words and each layer's own number.
    (
        "YEV5024",
        "`subsequence` copies a range inside 0 to {length}, and this call asked for {from} to {to}",
    ),
    // The interpreter's sentence for the same condition, word for word (part 08 §8.5): a run that
    // recurses without a base case stops at the depth the language documents rather than growing
    // the host's stack until the process is killed.
    (
        "YEV5025",
        "maximum call depth ({depth}) reached in `{name}`; is a recursive call missing its base case?",
    ),
    // The interpreter's sentence for the same condition, word for word (part 07 §7.1): a `Float64`
    // holds the finite range, so a computation that leaves it stops rather than answering infinity.
    (
        "YEV5026",
        "the value `{value}` is outside the range of `{type}`, which holds {range}",
    ),
    // The report a panic carries is built where the panic is, with the interpreter's sentence, so
    // the fault holds it whole (part 12 §12.8).
    ("YEV5027", "{report}"),
    // The interpreter's sentence for the same condition, word for word (part 09 §9.4): a byte read
    // from outside a text. The number is this evaluator's own, because it reports a module.
    (
        "YEV5031",
        "`text_byte` reads a byte inside the text, which is {length} bytes long, and position {position} is not inside it",
    ),
    // The interpreter's sentence for the same condition, word for word (part 09 §9.4): a range the
    // text does not have. The number is this evaluator's own, because it reports a module.
    (
        "YEV5032",
        "`text_slice` takes a range inside the text, which is {length} bytes long, and {from} to {to} is not one",
    ),
    // The interpreter's sentence for the same condition, word for word (part 09 §9.4): a cut that
    // falls inside a character.
    (
        "YEV5033",
        "`text_slice` cuts at {from} and {to}, and a cut inside a character is not a text",
    ),
    // The three file faults carry this evaluator's own numbers, for the reason the three above do:
    // a module is what it reports, and this module's codes are the 5xxx range. They shared numbers
    // with the back ends' stops for a file larger than the bytes a run holds for one and for bytes
    // that do not fit in memory as a list of values - two meanings under one number, which is what a
    // code is not allowed to have. The indices do not move, so nothing that names a fault shifts,
    // and no code in this table is one the interpreter or a back end raises.
    ("YEV5041", "a run names a file it cannot open"),
    ("YEV5042", "a run reads a file it cannot read"),
    ("YEV5043", "a run writes a file it cannot write"),
    // The byte a `write_bytes` was given that is not one. This evaluator's own number, for the
    // reason the three above carry their own: a module is what it reports.
    (
        "YEV5044",
        "`write_bytes` writes bytes, which are 0 to 255, and {value} is not one",
    ),
];

/// The index of the fault for a run of a name the module does not declare.
pub const NO_ENTRY: usize = 0;
/// The index of the fault for arguments that are not the entry's parameters.
pub const ARGUMENTS: usize = 1;
/// The index of the fault for a division by zero.
pub const DIVISION: usize = 2;
/// The index of the fault for a run that executes too many instructions.
pub const STEPS: usize = 3;
/// The index of the fault for output that could not be written.
pub const OUTPUT: usize = 4;
/// The index of the fault for a field read from a case the value is not.
pub const WRONG_CASE: usize = 5;
/// The index of the fault for a run that reaches a trap.
pub const TRAP: usize = 6;
/// The index of the fault for an integer that does not fit the type it is computed in.
pub const OVERFLOW: usize = 7;
/// The index of the fault for a conversion the type it asks for cannot hold.
pub const CONVERSION: usize = 8;
/// The index of the fault for reading the value of a `none`.
pub const UNWRAP: usize = 9;
/// The index of the fault for a position a list does not have.
pub const OUTSIDE: usize = 10;
/// The index of the fault for a range a list does not have.
pub const SUBSEQUENCE_OUTSIDE: usize = 11;
/// The index of the fault for a run that recurses past the call-depth limit.
pub const DEPTH: usize = 12;
/// The index of the fault for a `Float64` that leaves the range the type holds.
pub const FLOAT_RANGE: usize = 13;
/// The index of the fault for a run that reaches a `panic`.
pub const PANIC: usize = 14;
/// The index of the fault for a byte read from outside a text.
pub const TEXT_BYTE_OUTSIDE: usize = 15;
/// The index of the fault for a range a text does not have.
pub const TEXT_SLICE_OUTSIDE: usize = 16;
/// The index of the fault for a cut inside a character.
pub const TEXT_SLICE_CUT: usize = 17;
/// The index of the fault for a file a run cannot open.
pub const FILE_OPEN: usize = 18;
/// The index of the fault for a file a run cannot read.
pub const FILE_READ: usize = 19;
/// The index of the fault for a file a run cannot write.
pub const FILE_WRITE: usize = 20;
/// The index of the fault for a value `write_bytes` was given that is not a byte.
pub const BYTE_RANGE: usize = 21;

/// A fault of the given kind, in `where_`.
fn fault(kind: usize, where_: String) -> Fault {
    Fault {
        code: FAULTS[kind].0,
        message: format!("{where_}: {}", FAULTS[kind].1),
        frames: Vec::new(),
    }
}

/// How many instructions one run may execute, so a module that does not finish is stopped rather
/// than running until the process is killed.
pub const MAX_STEPS: usize = 10_000_000;

/// How many calls deep a run may go, which is the depth the language documents for the interpreter
/// as well (part 08 §8.5): the limit is a property of the language, not of the layer that enforces
/// it, so a module that recurses without a base case stops with the same sentence.
pub const MAX_CALL_DEPTH: usize = crate::interp::MAX_CALL_DEPTH;

/// Run `entry` with `args`, and answer what it returns.
///
/// The module is validated first, so every structural rule this evaluator relies on below (a jump
/// goes to a block the function has, a block ends with a terminator, an operation's operands are
/// `Int64`, a branch tests a `Bool`) is one the validator has already established. A module that is
/// not a YIR module is refused with the rule it breaks, not with a fault invented here. What
/// remains is what only a run can find: a name the module does not declare, arguments that are not
/// the parameters, a division by zero, and a program that does not finish.
///
/// What the program prints goes to `out`, in the rendering the language itself gives a value, so a
/// run and the interpreter can be compared by their output (part 16 §16.3).
pub fn run(
    module: &Module,
    entry: &str,
    args: &[Value],
    source: Option<&Source>,
    out: &mut (dyn Write + Send),
) -> Result<Value, Fault> {
    let base = std::env::current_dir().unwrap_or_default();
    run_in(module, entry, args, source, &base, out)
}

/// Run a module with the directory a relative path is a path in, which the caller decides: the
/// interpreter takes one for the same reason, so one program names one file on either path
/// (part 11 §11.5).
pub fn run_in(
    module: &Module,
    entry: &str,
    args: &[Value],
    source: Option<&Source>,
    base: &std::path::Path,
    out: &mut (dyn Write + Send),
) -> Result<Value, Fault> {
    // The run gets the stack the compiler gives it, so the depth the language documents is reached
    // before the host's stack is: the limit is the language's number and the host's stack is not a
    // limit the language has. It raises the ceiling rather than removing the dependence, which is
    // what a trampoline in a real back end would do (part 16 §16.2).
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("yev-module".to_string())
            .stack_size(crate::interp::RUN_STACK_BYTES)
            .spawn_scoped(scope, || run_here(module, entry, args, source, base, out))
            .expect("the module thread starts");
        match handle.join() {
            Ok(answer) => answer,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// The path a name is a path at: an absolute one is itself, and a relative one is a path in the
/// directory the run was given, which is what the interpreter does with the same name (part 11
/// §11.5). One rule in one place, because two runs of one program have to name one file.
fn resolve(base: &std::path::Path, path: &str) -> std::path::PathBuf {
    let written = std::path::Path::new(path);
    if written.is_absolute() {
        written.to_path_buf()
    } else {
        base.join(written)
    }
}

/// A run, on the stack its caller gave it.
fn run_here(
    module: &Module,
    entry: &str,
    args: &[Value],
    source: Option<&Source>,
    base: &std::path::Path,
    out: &mut dyn Write,
) -> Result<Value, Fault> {
    if let Err(violation) = validate(module) {
        return Err(Fault {
            code: violation.code(),
            message: violation.message,

            frames: Vec::new(),
        });
    }
    let Some(function) = module.functions.iter().find(|other| other.name == entry) else {
        return Err(fault(NO_ENTRY, format!("`{entry}` is run")));
    };
    let takes = function.params.len();
    if args.len() != takes
        || !function
            .params
            .iter()
            .zip(args)
            .all(|(declared, given)| *declared == given.ty())
    {
        return Err(fault(
            ARGUMENTS,
            format!("`{entry}` takes {takes} arguments"),
        ));
    }
    let mut steps = 0usize;
    // The calls in progress, innermost last, each with the position its call is written at: what a
    // report names (part 12 §12.8).
    let mut context = Context {
        frames: Vec::new(),
        source,
        tasks: 0,
        base: base.to_path_buf(),
        files: Vec::new(),
        file_names: Vec::new(),
        queue: Vec::new(),
        finished: std::collections::HashSet::new(),
    };
    let answer = call(module, function, args, out, &mut steps, 0, &mut context);
    // The tasks a program never joined run before it ends, and a run that stopped does not: a stop
    // is the answer, and running the queue after it would print past the failure (part 13 13.4).
    let answer = answer?;
    drain(module, 0, out, &mut steps, 0, &mut context)?;
    Ok(answer)
}

/// What a run carries beside its values: the calls in progress and the text they are written in.
struct Context<'a> {
    /// The calls in progress, innermost last, each with the position its call is written at.
    frames: Vec<(String, u32)>,
    /// The program's text, which turns an offset into a line. A module built without one names the
    /// calls and not the lines.
    source: Option<&'a Source>,
    /// How many tasks the run has started: the identity a `spawn` answers is this counter plus one,
    /// so the program itself is 0 and no task is ever given it (`docs/ydi.md`).
    tasks: u64,
    /// The directory a relative path is a path in, which the run's caller decides: the interpreter
    /// takes one for the same reason, and a program that writes a relative path has to write it in
    /// the same place on either path (part 11 §11.5).
    base: std::path::PathBuf,
    /// The files the run has opened, by the handle the program holds: a handle is the position in
    /// this table, so a handle passed to a call names the same file in the callee (part 11 §11.5).
    files: Vec<Option<std::fs::File>>,
    /// The name each handle was opened with, by the same position, so a read or a write that fails
    /// can name the file the interpreter names: the interpreter says "cannot read `/tmp`: ..." and
    /// this layer said "cannot read a file: ...", which is the same fault described twice with one
    /// of the descriptions missing the one thing a person needs to find it.
    file_names: Vec<String>,
    /// The tasks that have been spawned and have not finished, in the order they were spawned.
    queue: Vec<(u64, String)>,
    /// The tasks that have run to completion.
    finished: std::collections::HashSet<u64>,
}

/// Run queued tasks until `target` has finished, or, with 0, until the queue is empty.
///
/// This is the language's rule as the corpus states it: `join` drains the queue in the order the
/// tasks were spawned, and the run drains what is left before it ends (part 13 13.4).
fn drain(
    module: &Module,
    target: u64,
    out: &mut dyn Write,
    steps: &mut usize,
    depth: usize,
    context: &mut Context,
) -> Result<(), Fault> {
    loop {
        if target != 0 && context.finished.contains(&target) {
            return Ok(());
        }
        if context.queue.is_empty() {
            return Ok(());
        }
        let (identity, name) = context.queue.remove(0);
        let callee = module
            .functions
            .iter()
            .find(|other| other.name == name)
            .expect("validated: a spawn names a function the module declares");
        let answer = call(module, callee, &[], out, steps, depth + 1, context);
        answer?;
        context.finished.insert(identity);
    }
}

fn call(
    module: &Module,
    function: &Function,
    args: &[Value],
    out: &mut dyn Write,
    steps: &mut usize,
    depth: usize,
    context: &mut Context,
) -> Result<Value, Fault> {
    if depth > MAX_CALL_DEPTH {
        return Err(Fault {
            code: FAULTS[DEPTH].0,
            message: FAULTS[DEPTH]
                .1
                .replace("{depth}", &MAX_CALL_DEPTH.to_string())
                .replace("{name}", &function.name),

            frames: Vec::new(),
        });
    }
    // One slot per value the function defines, in the numbering the validator checked, so a block
    // that runs out of textual order still writes its value where the uses read it.
    let slots = function
        .blocks
        .iter()
        .flat_map(|block| block.insts.iter())
        .filter_map(|inst| inst.defined())
        .map(|value| value.0 as usize + 1)
        .max()
        .unwrap_or(0);
    let mut values: Vec<Value> = vec![Value::Unit; slots];
    let mut block = function.blocks[0].id;
    // The block the current one was entered from, which is what a phi chooses by.
    let mut came_from: Option<BlockId> = None;
    loop {
        let current = function
            .blocks
            .iter()
            .find(|other| other.id == block)
            .expect("validated: a jump goes to a block the function has");
        let mut next = None;
        for inst in &current.insts {
            *steps += 1;
            if *steps > MAX_STEPS {
                return Err(fault(STEPS, format!("function `{}`", function.name)));
            }
            match inst {
                Inst::Const { dst, value } => {
                    let value = match value {
                        Constant::Int(value) => Value::Int(*value),
                        Constant::Float(value) => Value::Float(*value),
                        Constant::Bool(value) => Value::Bool(*value),
                        Constant::Unit => Value::Unit,
                        Constant::Str(value) => Value::Str(value.clone()),
                    };
                    define(&mut values, *dst, value);
                }
                Inst::Param { dst, index } => {
                    define(&mut values, *dst, args[*index].clone());
                }
                Inst::Bin {
                    dst, op, lhs, rhs, ..
                } => {
                    let left = values[lhs.0 as usize].clone();
                    let right = values[rhs.0 as usize].clone();
                    let value = binary(function, *op, left, right)?;
                    define(&mut values, *dst, value);
                }
                Inst::Call {
                    dst,
                    function: callee,
                    args: passed,
                    offset,
                    line: _,
                } => {
                    let callee = module
                        .functions
                        .iter()
                        .find(|other| other.name == *callee)
                        .expect("validated: a call names a function the module declares");
                    let arguments: Vec<Value> = passed
                        .iter()
                        .map(|arg| values[arg.0 as usize].clone())
                        .collect();
                    // The callee's name with the position its call is written at is what a report
                    // names, innermost first, exactly as the interpreter's frames do (part 12 §12.8).
                    context
                        .frames
                        .push((crate::link::written_name(&callee.name).to_string(), *offset));
                    let answer = call(module, callee, &arguments, out, steps, depth + 1, context);
                    context.frames.pop();
                    let value = answer?;
                    define(&mut values, *dst, value);
                }
                // A task started here runs to completion inside this instruction, so the run
                // continues after it and nothing is left to wait for: the same order the emitted
                // assembly runs in, and the same order the interpreter's queue reaches for a task
                // that is joined before anything else runs (`docs/ydi.md`).
                Inst::Spawn {
                    dst,
                    function: callee,
                    ..
                } => {
                    // A task is queued here, not run here: it runs when a `join` drains the queue or
                    // when the run ends, in the order the tasks were spawned (part 13 13.4).
                    context.tasks += 1;
                    let identity = context.tasks;
                    context.queue.push((identity, callee.clone()));
                    define(&mut values, *dst, Value::Task(identity));
                }
                Inst::Join { value } => {
                    let Value::Task(target) = values[value.0 as usize] else {
                        unreachable!("validated: a join takes a Task")
                    };
                    drain(module, target, out, steps, depth, context)?;
                }
                Inst::Phi { dst, incoming, .. } => {
                    let from = came_from
                        .expect("validated: a block that has a phi is entered from another one");
                    let value = incoming
                        .iter()
                        .find(|(block, _)| *block == from)
                        .map(|(_, value)| values[value.0 as usize].clone())
                        .expect("validated: a phi names a value for every block that enters it");
                    define(&mut values, *dst, value);
                }
                Inst::Func { dst, ty, name } => {
                    define(
                        &mut values,
                        *dst,
                        Value::Closure {
                            ty: ty.clone(),
                            name: name.clone(),
                            captures: std::sync::Arc::new(Vec::new()),
                        },
                    );
                }
                Inst::Closure {
                    dst,
                    ty,
                    name,
                    captures,
                } => {
                    let captured: Vec<Value> = captures
                        .iter()
                        .map(|used| values[used.0 as usize].clone())
                        .collect();
                    define(
                        &mut values,
                        *dst,
                        Value::Closure {
                            ty: ty.clone(),
                            name: name.clone(),
                            captures: std::sync::Arc::new(captured),
                        },
                    );
                }
                Inst::CallValue {
                    dst,
                    ty: _,
                    callee,
                    args,
                    offset,
                    line: _,
                } => {
                    let found = values[callee.0 as usize].clone();
                    let Value::Closure { name, captures, .. } = found else {
                        unreachable!("validated: a call through a value names a function")
                    };
                    let target = module
                        .functions
                        .iter()
                        .find(|other| other.name == name)
                        .expect("validated: the function a value names is declared");
                    // The captured copies come first, then the call's own arguments: that is the
                    // order the lifted function takes them in.
                    let mut arguments: Vec<Value> = captures.as_ref().clone();
                    arguments.extend(args.iter().map(|arg| values[arg.0 as usize].clone()));
                    // A call through a value is a call in progress like any other, so it pushes a
                    // frame, and the name is the one the program's author wrote: the function's own
                    // name when the value wraps a function the program declared, and `an anonymous
                    // function` when it wraps a body the lift made, which the lift's own naming
                    // marks (part 08 §8.5, part 12 §12.8).
                    let frame = if crate::lower::is_lifted(&name) {
                        crate::diagnostic::ANONYMOUS.to_string()
                    } else {
                        crate::link::written_name(&name).to_string()
                    };
                    context.frames.push((frame, *offset));
                    let value = call(module, target, &arguments, out, steps, depth + 1, context);
                    context.frames.pop();
                    let value = value?;
                    define(&mut values, *dst, value);
                }
                Inst::Set {
                    dst,
                    ty,
                    values: built,
                } => {
                    let mut entries: Vec<Value> = Vec::new();
                    for used in built {
                        let value = values[used.0 as usize].clone();
                        if !entries.iter().any(|other| equal(other, &value)) {
                            entries.push(value);
                        }
                    }
                    define(
                        &mut values,
                        *dst,
                        Value::Set {
                            ty: ty.clone(),
                            entries: std::sync::Arc::new(entries),
                        },
                    );
                }
                Inst::SetHas { dst, set, value } => {
                    let found = values[set.0 as usize].clone();
                    let Value::Set { entries, .. } = found else {
                        unreachable!("validated: a set is asked about a value")
                    };
                    let wanted = values[value.0 as usize].clone();
                    let answer = entries.iter().any(|other| equal(other, &wanted));
                    define(&mut values, *dst, Value::Bool(answer));
                }
                Inst::SetValues { dst, set } => {
                    let found = values[set.0 as usize].clone();
                    let Value::Set { entries, .. } = found else {
                        unreachable!("validated: a set's values are read from a set")
                    };
                    define(
                        &mut values,
                        *dst,
                        Value::List(std::sync::Arc::new(entries.as_ref().clone())),
                    );
                }
                Inst::Map {
                    dst,
                    ty,
                    keys,
                    values: built,
                } => {
                    let mut entries: Vec<(Value, Value)> = Vec::new();
                    for (key, value) in keys.iter().zip(built.iter()) {
                        let key = values[key.0 as usize].clone();
                        let value = values[value.0 as usize].clone();
                        // A key written twice keeps its first position and its last value, which is
                        // what the language's own map does (part 07 §7.2).
                        match entries.iter_mut().find(|(other, _)| equal(other, &key)) {
                            Some(entry) => entry.1 = value,
                            None => entries.push((key, value)),
                        }
                    }
                    define(
                        &mut values,
                        *dst,
                        Value::Map {
                            ty: ty.clone(),
                            entries: std::sync::Arc::new(entries),
                        },
                    );
                }
                Inst::MapGet {
                    dst,
                    ty: _,
                    map,
                    key,
                } => {
                    let found = values[map.0 as usize].clone();
                    let Value::Map { entries, .. } = found else {
                        unreachable!("validated: a value is read from a map")
                    };
                    let wanted = values[key.0 as usize].clone();
                    let answer = match lookup(&entries, &wanted) {
                        Some(value) => Value::Some(Box::new(value.clone())),
                        None => Value::None,
                    };
                    define(&mut values, *dst, answer);
                }
                Inst::MapHas { dst, map, key } => {
                    let found = values[map.0 as usize].clone();
                    let Value::Map { entries, .. } = found else {
                        unreachable!("validated: a map is asked about a key")
                    };
                    let wanted = values[key.0 as usize].clone();
                    let answer = lookup(&entries, &wanted).is_some();
                    define(&mut values, *dst, Value::Bool(answer));
                }
                Inst::MapKeys { dst, map } | Inst::MapValues { dst, map } => {
                    let found = values[map.0 as usize].clone();
                    let Value::Map { entries, .. } = found else {
                        unreachable!("validated: a map's keys are read from a map")
                    };
                    let items: Vec<Value> = if matches!(inst, Inst::MapKeys { .. }) {
                        entries.iter().map(|(key, _)| key.clone()).collect()
                    } else {
                        entries.iter().map(|(_, value)| value.clone()).collect()
                    };
                    define(&mut values, *dst, Value::List(std::sync::Arc::new(items)));
                }
                Inst::Range { dst, from, to } => {
                    let (Value::Int(from), Value::Int(to)) = (
                        values[from.0 as usize].clone(),
                        values[to.0 as usize].clone(),
                    ) else {
                        unreachable!("validated: a range's bounds are Int64")
                    };
                    define(&mut values, *dst, Value::Range(from, to));
                }
                Inst::RangeFrom { dst, value } => {
                    let Value::Range(from, _) = values[value.0 as usize].clone() else {
                        unreachable!("validated: a range's start is read from a range")
                    };
                    define(&mut values, *dst, Value::Int(from));
                }
                Inst::RangeTo { dst, value } => {
                    let Value::Range(_, to) = values[value.0 as usize].clone() else {
                        unreachable!("validated: a range's end is read from a range")
                    };
                    define(&mut values, *dst, Value::Int(to));
                }
                Inst::List {
                    dst, values: built, ..
                } => {
                    let items: Vec<Value> = built
                        .iter()
                        .map(|value| values[value.0 as usize].clone())
                        .collect();
                    define(&mut values, *dst, Value::List(std::sync::Arc::new(items)));
                }
                Inst::TextByte {
                    dst,
                    text,
                    position,
                } => {
                    let Value::Str(found) = values[text.0 as usize].clone() else {
                        unreachable!("validated: a byte is read from a text")
                    };
                    let Value::Int(index) = values[position.0 as usize] else {
                        unreachable!("validated: a byte's position is a number")
                    };
                    let byte = usize::try_from(index)
                        .ok()
                        .and_then(|index| found.as_bytes().get(index).copied());
                    let Some(byte) = byte else {
                        return Err(Fault {
                            code: FAULTS[TEXT_BYTE_OUTSIDE].0,
                            message: FAULTS[TEXT_BYTE_OUTSIDE]
                                .1
                                .replace("{length}", &found.len().to_string())
                                .replace("{position}", &index.to_string()),
                            frames: Vec::new(),
                        });
                    };
                    values[dst.0 as usize] = Value::Int(byte as i64);
                }
                Inst::Open { dst, path, create } => {
                    let Value::Str(named) = values[path.0 as usize].clone() else {
                        unreachable!("validated: a file is opened by a path")
                    };
                    let resolved = resolve(&context.base, &named);
                    let opened = if *create {
                        std::fs::File::create(&resolved)
                    } else {
                        std::fs::File::open(&resolved)
                    };
                    let file = match opened {
                        Ok(file) => file,
                        // The interpreter stops a run the same way under its own code for it: one
                        // condition, one code per layer, and this layer's codes are the 5xxx range
                        // because a module is what it reports.
                        Err(error) => {
                            return Err(Fault {
                                code: FAULTS[FILE_OPEN].0,
                                message: format!("cannot open `{named}`: {error}"),
                                frames: Vec::new(),
                            })
                        }
                    };
                    context.files.push(Some(file));
                    context.file_names.push(named.clone());
                    let handle = (context.files.len() - 1) as u64;
                    define(&mut values, *dst, Value::File(handle));
                }
                Inst::ReadText { dst, file } => {
                    let Value::File(handle) = values[file.0 as usize] else {
                        unreachable!("validated: a text is read through a handle")
                    };
                    let mut bytes = Vec::new();
                    if let Some(open) = context
                        .files
                        .get_mut(handle as usize)
                        .and_then(|slot| slot.as_mut())
                    {
                        use std::io::Read as _;
                        // A `&File` reads as readily as a `File` does, which is what lets a borrow
                        // read without the caller giving the handle up.
                        let named = &context.file_names[handle as usize];
                        (&*open).read_to_end(&mut bytes).map_err(|error| Fault {
                            code: FAULTS[FILE_READ].0,
                            message: format!("cannot read `{named}`: {error}"),
                            frames: Vec::new(),
                        })?;
                    }
                    define(
                        &mut values,
                        *dst,
                        Value::Str(String::from_utf8_lossy(&bytes).into_owned()),
                    );
                }
                Inst::WriteText { file, text } => {
                    let Value::File(handle) = values[file.0 as usize] else {
                        unreachable!("validated: a text is written through a handle")
                    };
                    let Value::Str(text) = values[text.0 as usize].clone() else {
                        unreachable!("validated: a text is what a handle is written with")
                    };
                    if let Some(open) = context
                        .files
                        .get_mut(handle as usize)
                        .and_then(|slot| slot.as_mut())
                    {
                        use std::io::Write as _;
                        let named = &context.file_names[handle as usize];
                        (&*open).write_all(text.as_bytes()).map_err(|error| Fault {
                            code: FAULTS[FILE_WRITE].0,
                            message: format!("cannot write to `{named}`: {error}"),
                            frames: Vec::new(),
                        })?;
                    }
                }
                Inst::WriteBytes { file, bytes } => {
                    let Value::File(handle) = values[file.0 as usize] else {
                        unreachable!("validated: bytes are written through a handle")
                    };
                    let Value::List(items) = values[bytes.0 as usize].clone() else {
                        unreachable!("validated: a list of bytes is what is written")
                    };
                    let mut written: Vec<u8> = Vec::with_capacity(items.len());
                    for item in items.iter() {
                        let Value::Int(value) = item else {
                            unreachable!("validated: a list of numbers is what is written")
                        };
                        if !(0..=255).contains(value) {
                            return Err(Fault {
                                code: FAULTS[BYTE_RANGE].0,
                                message: FAULTS[BYTE_RANGE]
                                    .1
                                    .replace("{value}", &value.to_string()),
                                frames: Vec::new(),
                            });
                        }
                        written.push(*value as u8);
                    }
                    if let Some(open) = context
                        .files
                        .get_mut(handle as usize)
                        .and_then(|slot| slot.as_mut())
                    {
                        use std::io::Write as _;
                        let named = &context.file_names[handle as usize];
                        (&*open).write_all(&written).map_err(|error| Fault {
                            code: FAULTS[FILE_WRITE].0,
                            message: format!("cannot write to `{named}`: {error}"),
                            frames: Vec::new(),
                        })?;
                    }
                }
                Inst::Release { file, close } => {
                    let Value::File(handle) = values[file.0 as usize] else {
                        unreachable!("validated: a handle is what a scope releases")
                    };
                    // A release that closes ends the file here, which flushes what was written
                    // through it. A release that does not close is a handle that moved: the name
                    // it came from no longer holds it and the name it went to does.
                    if *close {
                        if let Some(slot) = context.files.get_mut(handle as usize) {
                            *slot = None;
                        }
                    }
                }
                Inst::ReadBytes { dst, path } => {
                    let Value::Str(named) = values[path.0 as usize].clone() else {
                        unreachable!("validated: a file is read from a path")
                    };
                    let answer = match std::fs::read(&named) {
                        Ok(bytes) => {
                            let items: Vec<Value> =
                                bytes.iter().map(|byte| Value::Int(*byte as i64)).collect();
                            Value::Some(Box::new(Value::List(std::sync::Arc::new(items))))
                        }
                        Err(_) => Value::None,
                    };
                    values[dst.0 as usize] = answer;
                }
                Inst::TextSlice {
                    dst,
                    text,
                    from,
                    to,
                } => {
                    let Value::Str(found) = values[text.0 as usize].clone() else {
                        unreachable!("validated: a slice is taken from a text")
                    };
                    let (Value::Int(start), Value::Int(end)) = (
                        values[from.0 as usize].clone(),
                        values[to.0 as usize].clone(),
                    ) else {
                        unreachable!("validated: a slice's bounds are numbers")
                    };
                    let length = found.len() as i64;
                    if start < 0 || end < start || end > length {
                        return Err(Fault {
                            code: FAULTS[TEXT_SLICE_OUTSIDE].0,
                            message: FAULTS[TEXT_SLICE_OUTSIDE]
                                .1
                                .replace("{length}", &length.to_string())
                                .replace("{from}", &start.to_string())
                                .replace("{to}", &end.to_string()),
                            frames: Vec::new(),
                        });
                    }
                    let (start, end) = (start as usize, end as usize);
                    if !found.is_char_boundary(start) || !found.is_char_boundary(end) {
                        return Err(Fault {
                            code: FAULTS[TEXT_SLICE_CUT].0,
                            message: FAULTS[TEXT_SLICE_CUT]
                                .1
                                .replace("{from}", &start.to_string())
                                .replace("{to}", &end.to_string()),
                            frames: Vec::new(),
                        });
                    }
                    values[dst.0 as usize] = Value::Str(found[start..end].to_string());
                }
                Inst::TextLength { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let count = match found {
                        Value::Str(text) => text.len() as i64,
                        _ => unreachable!("validated: a text's length is read from a text"),
                    };
                    values[dst.0 as usize] = Value::Int(count);
                }
                Inst::FloatParse { dst, text } => {
                    // The nearest float to the decimal the text holds, or `none` when the text is
                    // not a number (part 20 §20.2). The parse is Rust's, which is correctly
                    // rounded, so the evaluated path and the interpreter answer the same value for
                    // the same text rather than two roundings of it.
                    let found = values[text.0 as usize].clone();
                    let written = match found {
                        Value::Str(text) => text,
                        _ => unreachable!("validated: a parse is given a text"),
                    };
                    values[dst.0 as usize] = match written.parse::<f64>() {
                        Ok(number) => Value::Some(Box::new(Value::Float(number))),
                        Err(_) => Value::None,
                    };
                }
                Inst::FloatText { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let number = match found {
                        Value::Float(number) => number,
                        _ => unreachable!("validated: the digits of a float are read from one"),
                    };
                    values[dst.0 as usize] = Value::Str(format!("{number:?}"));
                }
                Inst::IntText { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let digits = match found {
                        Value::Int(number) => number.to_string(),
                        _ => unreachable!("validated: the digits of an integer are read from one"),
                    };
                    values[dst.0 as usize] = Value::Str(digits);
                }
                Inst::Length { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let count = match found {
                        Value::List(items) => items.len(),
                        Value::Map { entries, .. } => entries.len(),
                        Value::Set { entries, .. } => entries.len(),
                        _ => unreachable!("validated: a length is read from a list or a map"),
                    };
                    define(&mut values, *dst, Value::Int(count as i64));
                }
                Inst::Subsequence {
                    dst,
                    ty: _,
                    list,
                    from,
                    to,
                } => {
                    let found = values[list.0 as usize].clone();
                    let Value::List(items) = found else {
                        unreachable!("validated: a subsequence is taken from a list");
                    };
                    let Value::Int(first) = values[from.0 as usize] else {
                        unreachable!("validated: a position is an Int64");
                    };
                    let Value::Int(last) = values[to.0 as usize] else {
                        unreachable!("validated: a position is an Int64");
                    };
                    // The range is checked when the program runs, because it may be computed: a
                    // range that is not inside the list is refused with the code the interpreter
                    // uses and the same sentence, so the two paths stop the same way (part 07 §7.2).
                    if first < 0 || last < first || last as usize > items.len() {
                        return Err(Fault {
                            code: FAULTS[SUBSEQUENCE_OUTSIDE].0,
                            message: FAULTS[SUBSEQUENCE_OUTSIDE]
                                .1
                                .replace("{from}", &first.to_string())
                                .replace("{to}", &last.to_string())
                                .replace("{length}", &items.len().to_string()),

                            frames: Vec::new(),
                        });
                    }
                    let copy = items[first as usize..last as usize].to_vec();
                    define(&mut values, *dst, Value::List(std::sync::Arc::new(copy)));
                }
                Inst::At { dst, value, index } => {
                    let found = values[value.0 as usize].clone();
                    let Value::List(items) = found else {
                        unreachable!("validated: a position is read from a list");
                    };
                    let Value::Int(position) = values[index.0 as usize] else {
                        unreachable!("validated: a position is an Int64");
                    };
                    let inside = usize::try_from(position)
                        .ok()
                        .and_then(|position| items.get(position));
                    let Some(item) = inside else {
                        return Err(outside(&items, position));
                    };
                    define(&mut values, *dst, item.clone());
                }
                Inst::Append {
                    dst,
                    value,
                    element,
                    ..
                } => {
                    let found = values[value.0 as usize].clone();
                    let Value::List(items) = found else {
                        unreachable!("validated: a value is added to a list");
                    };
                    let mut added = (*items).clone();
                    added.push(values[element.0 as usize].clone());
                    define(&mut values, *dst, Value::List(std::sync::Arc::new(added)));
                }
                Inst::Tuple { dst, values: built } => {
                    let items: Vec<Value> = built
                        .iter()
                        .map(|value| values[value.0 as usize].clone())
                        .collect();
                    define(&mut values, *dst, Value::Tuple(items));
                }
                Inst::Element { dst, value, index } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Tuple(items) = found else {
                        unreachable!("validated: an element is read from a tuple");
                    };
                    define(&mut values, *dst, items[*index].clone());
                }
                Inst::Some { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    define(&mut values, *dst, Value::Some(Box::new(found)));
                }
                Inst::None { dst, .. } => {
                    define(&mut values, *dst, Value::None);
                }
                Inst::IsSome { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    define(
                        &mut values,
                        *dst,
                        Value::Bool(matches!(found, Value::Some(_))),
                    );
                }
                Inst::Unwrap { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Some(inner) = found else {
                        return Err(fault(UNWRAP, format!("function `{}`", function.name)));
                    };
                    define(&mut values, *dst, *inner);
                }
                Inst::Convert { dst, value, to } => {
                    let found = values[value.0 as usize].clone();
                    let converted = convert(found, to.clone())?;
                    define(&mut values, *dst, converted);
                }
                Inst::Not { dst, value } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Bool(answer) = found else {
                        unreachable!("validated: a `not` takes a Bool");
                    };
                    define(&mut values, *dst, Value::Bool(!answer));
                }
                Inst::Copy { dst, value } => {
                    let value = values[value.0 as usize].clone();
                    define(&mut values, *dst, value);
                }
                Inst::Build { dst, name, fields } => {
                    let definition = module
                        .structs
                        .iter()
                        .find(|other| &other.name == name)
                        .expect("validated: a struct the module declares");
                    let built: Vec<(String, Value)> = definition
                        .fields
                        .iter()
                        .zip(fields)
                        .map(|((field, _), value)| {
                            (field.clone(), values[value.0 as usize].clone())
                        })
                        .collect();
                    define(&mut values, *dst, Value::Struct(name.clone(), built));
                }
                Inst::Field { dst, value, index } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Struct(_, fields) = &found else {
                        unreachable!("validated: a field is read from a struct");
                    };
                    define(&mut values, *dst, fields[*index].1.clone());
                }
                Inst::Case {
                    dst,
                    enumeration,
                    case,
                    fields,
                } => {
                    let definition = module
                        .enums
                        .iter()
                        .find(|other| &other.name == enumeration)
                        .expect("validated: an enum the module declares");
                    let _declared = definition
                        .cases
                        .iter()
                        .find(|(name, _)| name == case)
                        .expect("validated: a case the enum declares");
                    let built: Vec<Value> = fields
                        .iter()
                        .map(|value| values[value.0 as usize].clone())
                        .collect();
                    define(
                        &mut values,
                        *dst,
                        Value::Case {
                            enumeration: enumeration.clone(),
                            case: case.clone(),
                            fields: built,
                        },
                    );
                }
                Inst::IsCase { dst, value, case } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Case { case: is, .. } = &found else {
                        unreachable!("validated: a case is tested on an enum");
                    };
                    let answer = is == case;
                    define(&mut values, *dst, Value::Bool(answer));
                }
                Inst::CaseField {
                    dst,
                    value,
                    case,
                    index,
                } => {
                    let found = values[value.0 as usize].clone();
                    let Value::Case {
                        case: is, fields, ..
                    } = &found
                    else {
                        unreachable!("validated: a field is read from a case");
                    };
                    if is != case {
                        return Err(fault(
                            WRONG_CASE,
                            format!("function `{}` reads field {index} of `{case}`, and the value is `{is}`", function.name),
                        ));
                    }
                    define(&mut values, *dst, fields[*index].clone());
                }
                Inst::Print { values: printed } => {
                    let rendered: Vec<String> = printed
                        .iter()
                        .map(|value| values[value.0 as usize].written())
                        .collect();
                    writeln!(out, "{}", rendered.join(" ")).map_err(|error| {
                        fault(OUTPUT, format!("function `{}` ({error})", function.name))
                    })?;
                }
                Inst::Jump { target } => {
                    next = Some(*target);
                    break;
                }
                Inst::Panic {
                    message,
                    offset: _,
                    assertion,
                } => {
                    let Value::Str(text) = values[message.0 as usize].clone() else {
                        unreachable!("validated: a panic's message is a String");
                    };
                    // The text is the sentence the lowering built, in the interpreter's words:
                    // `panic: <message>` or `an assertion failed: <message>` (part 12 §12.8). The
                    // calls that led there are handed over as frames, innermost first, and the one
                    // renderer both paths use turns them into the rest of the line: a module does
                    // not punctuate a report of its own, so a native back end cannot render it
                    // differently (part 12 §12.8).
                    let frames: Vec<crate::diagnostic::Frame> = context
                        .frames
                        .iter()
                        .rev()
                        .map(|(name, at)| crate::diagnostic::Frame {
                            function: name.clone(),
                            // A module with no source names the calls and not the lines: it is a
                            // module built without a program's text, not a different language.
                            line: context.source.map(|source| source.line_col(*at as usize).0),
                            // A line number without a file cannot be followed in a project, so the
                            // file is named when the program is made of more than one.
                            file: context
                                .source
                                .filter(|source| source.regions().len() > 1)
                                .map(|source| source.name_at(*at as usize).to_string()),
                        })
                        .collect();
                    // The module has its own number for a report of either kind, and the sentence
                    // it carries says which it is; a native program speaks the interpreter's
                    // numbers, as it does for every other fault it reports (part 12 §12.8,
                    // part 16 §16.5).
                    let _ = assertion;
                    return Err(Fault {
                        code: FAULTS[PANIC].0,
                        message: text,
                        frames,
                    });
                }
                Inst::Trap { reason } => {
                    return Err(fault(
                        TRAP,
                        format!("function `{}`: {reason}", function.name),
                    ))
                }
                Inst::Branch {
                    cond,
                    then_block,
                    else_block,
                } => {
                    next = Some(match values[cond.0 as usize] {
                        Value::Bool(true) => *then_block,
                        Value::Bool(false) => *else_block,
                        ref other => {
                            unreachable!("validated: a branch tests a Bool, not {other:?}")
                        }
                    });
                    break;
                }
                Inst::Return { value } => {
                    return Ok(match value {
                        Some(value) => values[value.0 as usize].clone(),
                        None => Value::Unit,
                    })
                }
            }
        }
        came_from = Some(current.id);
        block = next.expect("validated: a block ends with a terminator");
    }
}

/// A number converted to the other type, the way the interpreter converts it: a float is truncated
/// toward zero, and a number the type cannot hold stops the run with the sentence the interpreter
/// stops with, so the two paths answer the same thing.
fn convert(value: Value, to: Type) -> Result<Value, Fault> {
    const INT64_RANGE: &str = "-9223372036854775808 to 9223372036854775807";
    let outside = |written: &str| Fault {
        code: FAULTS[CONVERSION].0,
        message: format!(
            "the value `{written}` is outside the range of `Int64`, which holds {INT64_RANGE}"
        ),

        frames: Vec::new(),
    };
    match (&value, &to) {
        (Value::Int(number), Type::F64) => Ok(Value::Float(*number as f64)),
        (Value::Float(number), Type::I64) => {
            // The top of the type is 9223372036854775807, which a `Float64` cannot
            // write; the nearest `Float64` above it is 2^63, and that value is
            // outside the range, so the upper bound is exclusive (part 16 §16.5).
            let bound = -(i64::MIN as f64);
            let truncated = number.trunc();
            let fits = truncated.is_finite() && truncated >= -bound && truncated < bound;
            if !fits {
                return Err(outside(&number.to_string()));
            }
            Ok(Value::Int(truncated as i64))
        }
        _ => unreachable!("validated: a conversion is between Int64 and Float64"),
    }
}

/// The fault for a position a list does not have, in the sentence the interpreter stops with.
///
/// The sentence lives in `FAULTS` as one literal so that the interpreter's copy of it and this one
/// are checked against each other (`tests/diagnostics_doc.rs` reads both), and filled here.
fn outside(items: &[Value], position: i64) -> Fault {
    Fault {
        code: FAULTS[OUTSIDE].0,
        message: FAULTS[OUTSIDE]
            .1
            .replace("{what}", "this list")
            .replace("{length}", &items.len().to_string())
            .replace("{position}", &position.to_string()),
        frames: Vec::new(),
    }
}

fn define(values: &mut [Value], dst: ValueId, value: Value) {
    values[dst.0 as usize] = value;
}

fn binary(function: &Function, op: Op, left: Value, right: Value) -> Result<Value, Fault> {
    // The validator has established that both operands have one type and that the operation takes
    // it, so the arms below are the types an operation has and nothing else.
    let where_ = || format!("function `{}`", function.name);
    Ok(match op {
        Op::Add => match (left, right) {
            (Value::Int(a), Value::Int(b)) => Value::Int(whole(a.checked_add(b), function, op)?),
            (Value::Float(a), Value::Float(b)) => finite(a + b)?,
            (Value::Str(a), Value::Str(b)) => Value::Str(a + &b),
            _ => unreachable!("validated: an operation's operands have the type it takes"),
        },
        Op::Sub => match (left, right) {
            (Value::Int(a), Value::Int(b)) => Value::Int(whole(a.checked_sub(b), function, op)?),
            (Value::Float(a), Value::Float(b)) => finite(a - b)?,
            _ => unreachable!("validated: an operation's operands have the type it takes"),
        },
        Op::Mul => match (left, right) {
            (Value::Int(a), Value::Int(b)) => Value::Int(whole(a.checked_mul(b), function, op)?),
            (Value::Float(a), Value::Float(b)) => finite(a * b)?,
            _ => unreachable!("validated: an operation's operands have the type it takes"),
        },
        Op::Div => match (left, right) {
            (Value::Int(_), Value::Int(0)) | (Value::Float(_), Value::Float(0.0)) => {
                return Err(fault(DIVISION, where_()))
            }
            (Value::Int(a), Value::Int(b)) => Value::Int(whole(a.checked_div(b), function, op)?),
            (Value::Float(a), Value::Float(b)) => finite(a / b)?,
            _ => unreachable!("validated: an operation's operands have the type it takes"),
        },
        Op::Rem => match (left, right) {
            (Value::Int(_), Value::Int(0)) => return Err(fault(DIVISION, where_())),
            // `Int64::MIN % -1` is 0: the quotient would leave the range and the remainder does not,
            // and the checked remainder answers nothing for the pair because the division it
            // computes first is the one that overflows (part 16 §16.2).
            (Value::Int(_), Value::Int(-1)) => Value::Int(0),
            (Value::Int(a), Value::Int(b)) => Value::Int(whole(a.checked_rem(b), function, op)?),
            _ => unreachable!("validated: an operation's operands have the type it takes"),
        },
        Op::Eq => Value::Bool(equal(&left, &right)),
        Op::NotEq => Value::Bool(!equal(&left, &right)),
        Op::Lt | Op::Le => {
            let answer = match (&left, &right) {
                (Value::Int(a), Value::Int(b)) => {
                    if op == Op::Lt {
                        a < b
                    } else {
                        a <= b
                    }
                }
                (Value::Float(a), Value::Float(b)) => {
                    if op == Op::Lt {
                        a < b
                    } else {
                        a <= b
                    }
                }
                _ => unreachable!("validated: a comparison takes two numbers of one type"),
            };
            Value::Bool(answer)
        }
    })
}

/// A `Float64` an operation computed, or the fault that it left the range the type holds.
///
/// `Float64` holds the finite range (part 07 §7.1), so an arithmetic result beyond it stops the run
/// with the interpreter's sentence rather than becoming an infinity the language does not have. A
/// `NaN` is not outside the range: it is not ordered against it, and the interpreter answers it, so
/// this does too.
fn finite(number: f64) -> Result<Value, Fault> {
    const BOUND: f64 = f64::MAX;
    if number.abs() > BOUND {
        let range = format!("-{BOUND:e} to {BOUND:e}");
        return Err(Fault {
            code: FAULTS[FLOAT_RANGE].0,
            message: FAULTS[FLOAT_RANGE]
                .1
                .replace("{value}", &number.to_string())
                .replace("{type}", "Float64")
                .replace("{range}", &range),

            frames: Vec::new(),
        });
    }
    Ok(Value::Float(number))
}

/// The integer an operation computed, or the fault that it does not fit the type it is computed in.
fn whole(value: Option<i64>, function: &Function, op: Op) -> Result<i64, Fault> {
    value.ok_or_else(|| {
        fault(
            OVERFLOW,
            format!("function `{}`, in `{}`", function.name, op.written()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yir::{Block, BlockId};

    fn constant(dst: u32, value: i64) -> Inst {
        Inst::Const {
            dst: ValueId(dst),
            value: Constant::Int(value),
        }
    }

    /// `fn add(a: Int64, b: Int64) -> Int64 { return a + b; }`
    fn add() -> Function {
        Function {
            captures: 0,
            name: "add".to_string(),
            params: vec![Type::I64, Type::I64],
            result: Type::I64,
            scopes: vec![None],
            variables: Vec::new(),
            blocks: vec![Block {
                id: BlockId(0),
                lines: Vec::new(),
                spans: Vec::new(),
                scopes: Vec::new(),
                insts: vec![
                    Inst::Param {
                        dst: ValueId(0),
                        index: 0,
                    },
                    Inst::Param {
                        dst: ValueId(1),
                        index: 1,
                    },
                    Inst::Bin {
                        in_place: false,
                        dst: ValueId(2),
                        op: Op::Add,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                    },
                    Inst::Return {
                        value: Some(ValueId(2)),
                    },
                ],
            }],
        }
    }

    /// `fn pick(flag: Bool) -> Int64`: a branch that answers one of two constants. Nothing is
    /// carried across the branch, because YIR has no phi yet, and a loop that carries a value is
    /// the increment that adds one.
    fn pick() -> Function {
        Function {
            captures: 0,
            name: "pick".to_string(),
            params: vec![Type::Bool],
            result: Type::I64,
            scopes: vec![None],
            variables: Vec::new(),
            blocks: vec![
                Block {
                    id: BlockId(0),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        Inst::Param {
                            dst: ValueId(0),
                            index: 0,
                        },
                        Inst::Branch {
                            cond: ValueId(0),
                            then_block: BlockId(1),
                            else_block: BlockId(2),
                        },
                    ],
                },
                Block {
                    id: BlockId(1),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        constant(1, 1),
                        Inst::Return {
                            value: Some(ValueId(1)),
                        },
                    ],
                },
                Block {
                    id: BlockId(2),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        constant(2, 2),
                        Inst::Return {
                            value: Some(ValueId(2)),
                        },
                    ],
                },
            ],
        }
    }

    fn module() -> Module {
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![add(), pick()],
        }
    }

    #[test]
    fn a_call_answers_what_the_arithmetic_says() {
        let value = run(
            &module(),
            "add",
            &[Value::Int(2), Value::Int(3)],
            None,
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(value, Value::Int(5));
    }

    #[test]
    fn a_branch_goes_to_the_block_its_condition_chooses() {
        let module = module();
        assert_eq!(
            run(&module, "pick", &[Value::Bool(true)], None, &mut Vec::new()).unwrap(),
            Value::Int(1)
        );
        assert_eq!(
            run(
                &module,
                "pick",
                &[Value::Bool(false)],
                None,
                &mut Vec::new()
            )
            .unwrap(),
            Value::Int(2)
        );
    }

    #[test]
    fn a_call_to_a_function_the_module_lacks_is_a_fault() {
        let fault = run(&module(), "missing", &[], None, &mut Vec::new()).unwrap_err();
        assert_eq!(fault.code, FAULTS[NO_ENTRY].0);
    }

    #[test]
    fn a_module_that_is_not_a_yir_module_is_refused_by_its_own_rule() {
        let mut doubled = module();
        doubled.functions.push(add());
        let fault = run(
            &doubled,
            "add",
            &[Value::Int(2), Value::Int(3)],
            None,
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(fault.code, crate::yir::RULES[crate::yir::NAME].0);
        assert!(
            fault
                .message
                .contains(crate::yir::RULES[crate::yir::NAME].1),
            "the validator's own sentence is the message: {}",
            fault.message
        );
    }

    #[test]
    fn arguments_that_are_not_the_parameters_are_a_fault() {
        let fault = run(&module(), "add", &[Value::Int(2)], None, &mut Vec::new()).unwrap_err();
        assert_eq!(fault.code, FAULTS[ARGUMENTS].0);
    }

    #[test]
    fn a_division_by_zero_is_a_fault_rather_than_a_value() {
        let mut broken = module();
        broken.functions[0].blocks[0].insts[2] = Inst::Bin {
            in_place: false,
            dst: ValueId(2),
            op: Op::Div,
            lhs: ValueId(0),
            rhs: ValueId(1),
        };
        let fault = run(
            &broken,
            "add",
            &[Value::Int(1), Value::Int(0)],
            None,
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(fault.code, FAULTS[DIVISION].0);
    }

    /// `fn show(n: Int64, ok: Bool) -> Unit`: prints both and returns nothing.
    fn show() -> Function {
        Function {
            captures: 0,
            name: "show".to_string(),
            params: vec![Type::I64, Type::Bool],
            result: Type::Unit,
            scopes: vec![None],
            variables: Vec::new(),
            blocks: vec![Block {
                id: BlockId(0),
                lines: Vec::new(),
                spans: Vec::new(),
                scopes: Vec::new(),
                insts: vec![
                    Inst::Param {
                        dst: ValueId(0),
                        index: 0,
                    },
                    Inst::Param {
                        dst: ValueId(1),
                        index: 1,
                    },
                    Inst::Print {
                        values: vec![ValueId(0), ValueId(1)],
                    },
                    Inst::Return { value: None },
                ],
            }],
        }
    }

    /// `fn sum(n: Int64) -> Int64`, a loop that carries two values through its header's phis.
    fn sum_function() -> Function {
        Function {
            captures: 0,
            name: "sum".to_string(),
            params: vec![Type::I64],
            result: Type::I64,
            scopes: vec![None],
            variables: Vec::new(),
            blocks: vec![
                Block {
                    id: BlockId(0),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        Inst::Param {
                            dst: ValueId(0),
                            index: 0,
                        },
                        constant(1, 0),
                        constant(2, 0),
                        Inst::Jump { target: BlockId(1) },
                    ],
                },
                Block {
                    id: BlockId(1),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        Inst::Phi {
                            dst: ValueId(3),
                            ty: Type::I64,
                            incoming: vec![(BlockId(0), ValueId(1)), (BlockId(2), ValueId(7))],
                        },
                        Inst::Phi {
                            dst: ValueId(4),
                            ty: Type::I64,
                            incoming: vec![(BlockId(0), ValueId(2)), (BlockId(2), ValueId(8))],
                        },
                        Inst::Bin {
                            in_place: false,
                            dst: ValueId(5),
                            op: Op::Lt,
                            lhs: ValueId(4),
                            rhs: ValueId(0),
                        },
                        Inst::Branch {
                            cond: ValueId(5),
                            then_block: BlockId(2),
                            else_block: BlockId(3),
                        },
                    ],
                },
                Block {
                    id: BlockId(2),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        constant(6, 1),
                        Inst::Bin {
                            in_place: false,
                            dst: ValueId(7),
                            op: Op::Add,
                            lhs: ValueId(3),
                            rhs: ValueId(4),
                        },
                        Inst::Bin {
                            in_place: false,
                            dst: ValueId(8),
                            op: Op::Add,
                            lhs: ValueId(4),
                            rhs: ValueId(6),
                        },
                        Inst::Jump { target: BlockId(1) },
                    ],
                },
                Block {
                    id: BlockId(3),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![Inst::Return {
                        value: Some(ValueId(3)),
                    }],
                },
            ],
        }
    }

    #[test]
    fn a_loop_carries_its_values_through_a_phi() {
        let module = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![sum_function()],
        };
        assert_eq!(
            run(&module, "sum", &[Value::Int(10)], None, &mut Vec::new()).unwrap(),
            Value::Int(45)
        );
        assert_eq!(
            run(&module, "sum", &[Value::Int(0)], None, &mut Vec::new()).unwrap(),
            Value::Int(0),
            "the loop is entered and left without a turn"
        );
    }

    /// `fn which(n: Int64) -> Bool` over `enum Shape { Dot, Circle(Int64) }`: builds `Circle(n)`,
    /// tests it, and reads its field.
    fn shapes() -> Module {
        Module {
            structs: Vec::new(),
            enums: vec![crate::yir::EnumDef {
                name: "Shape".to_string(),
                cases: vec![
                    ("Dot".to_string(), Vec::new()),
                    ("Circle".to_string(), vec![Type::I64]),
                ],
            }],
            functions: vec![Function {
                captures: 0,
                name: "which".to_string(),
                params: vec![Type::I64],
                result: Type::I64,
                scopes: vec![None],
                variables: Vec::new(),
                blocks: vec![Block {
                    id: BlockId(0),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        Inst::Param {
                            dst: ValueId(0),
                            index: 0,
                        },
                        Inst::Case {
                            dst: ValueId(1),
                            enumeration: "Shape".to_string(),
                            case: "Circle".to_string(),
                            fields: vec![ValueId(0)],
                        },
                        Inst::IsCase {
                            dst: ValueId(2),
                            value: ValueId(1),
                            case: "Circle".to_string(),
                        },
                        Inst::CaseField {
                            dst: ValueId(3),
                            value: ValueId(1),
                            case: "Circle".to_string(),
                            index: 0,
                        },
                        Inst::Return {
                            value: Some(ValueId(3)),
                        },
                    ],
                }],
            }],
        }
    }

    #[test]
    fn a_case_is_built_tested_and_read() {
        let module = shapes();
        assert_eq!(
            run(&module, "which", &[Value::Int(7)], None, &mut Vec::new()).unwrap(),
            Value::Int(7)
        );
        assert_eq!(Value::Int(7).written(), "7");
        assert_eq!(
            crate::yir::validate(&module),
            Ok(()),
            "the module the test builds is a YIR module"
        );
    }

    #[test]
    fn a_print_writes_the_values_the_way_the_interpreter_does() {
        let mut out = Vec::new();
        run(
            &Module {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: vec![show()],
            },
            "show",
            &[Value::Int(7), Value::Bool(true)],
            None,
            &mut out,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "7 true\n");
    }

    #[test]
    fn a_float_prints_the_way_the_language_prints_it() {
        let mut out = Vec::new();
        run(
            &Module {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: vec![show()],
            },
            "show",
            &[Value::Int(3), Value::Bool(false)],
            None,
            &mut out,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "3 false\n");
        assert_eq!(
            Value::Float(3.0).written(),
            "3",
            "one definition of printing"
        );
        assert_eq!(Value::Float(3.5).written(), "3.5");
        assert_eq!(Value::Unit.written(), "unit");
    }

    /// A writer that fails, so the fault for output that cannot be written is exercised.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no space"))
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_that_cannot_be_written_is_a_fault() {
        let fault = run(
            &Module {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: vec![show()],
            },
            "show",
            &[Value::Int(1), Value::Bool(true)],
            None,
            &mut Broken,
        )
        .unwrap_err();
        assert_eq!(fault.code, FAULTS[OUTPUT].0);
    }

    #[test]
    fn a_program_that_does_not_finish_is_stopped() {
        let mut forever = pick();
        // Both arms jump back to the first block, so nothing ever returns.
        forever.blocks[1].insts = vec![Inst::Jump { target: BlockId(0) }];
        forever.blocks[2].insts = vec![Inst::Jump { target: BlockId(0) }];
        let fault = run(
            &Module {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: vec![forever],
            },
            "pick",
            &[Value::Bool(true)],
            None,
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(fault.code, FAULTS[STEPS].0);
    }
}
