//! The type checker: every value has a static type, checked before the program
//! runs (specification part 07 §7.1, §7.3, §7.6).
//!
//! The checker walks the program after the resolver has settled names, arity and
//! mutability. It proves three things that the resolver cannot: that every
//! expression has a type, that the two sides of an operator agree, and that a
//! value is never used as a type it is not. What it records for the interpreter is
//! the type of every arithmetic expression, so a fixed width is enforced when the
//! program runs as well as when it is compiled.

use std::collections::HashMap;

use crate::ast::{
    Attribute, AttributeArgument, BinOp, ElseBranch, Expr, Pattern, Program, Stmt, TypeSyntax, UnOp,
};
use crate::derive::DERIVED_EQUALITY;
use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;
use crate::types::{signed_value, Type};

/// `print`, the only builtin that existed before the type system and the only one
/// that takes any number of arguments.
pub const PRINT: &str = "print";

/// `some(value)`, which builds a `?T`.
pub const SOME: &str = "some";

/// `ok(value)`, which builds the success half of a `Result`.
pub const OK: &str = "ok";

/// `err(value)`, which builds the failure half of a `Result`.
pub const ERR: &str = "err";

/// `range(from, to)`, the numbers from `from` up to `to`.
pub const RANGE: &str = "range";

/// `len(list)`, how many values a list holds.
pub const LEN: &str = "len";

/// `get(map, key)`: the value a key holds, when the map has that key.
pub const GET: &str = "get";

/// `has(map, key)` and `has(set, value)`: whether the container holds it.
pub const HAS: &str = "has";

/// `keys(map)`: the map's keys, in the order they were written.
pub const KEYS: &str = "keys";

/// `values(map)`: the map's values, in the order they were written.
pub const VALUES: &str = "values";
/// The builtin that copies a range of a sequence: part 07 §7.2.
pub const SUBSEQUENCE: &str = "subsequence";

/// `panic(message)`: stop the run with a report (part 12 §12.8).
pub const PANIC: &str = "panic";

/// `assert(condition, message)`: stop the run when the condition does not hold.
pub const ASSERT: &str = "assert";

/// `open(path)`: a handle on a file, opened for reading (part 11 §11.5).
pub const OPEN: &str = "open";

/// `create(path)`: a handle on a file, opened for writing.
pub const CREATE: &str = "create";

/// `read_text(file)`: what is left in a file, from the handle's position.
pub const READ_TEXT: &str = "read_text";

/// `text_length(text)`: how many bytes a text holds (part 20 §20.2).
pub const TEXT_LENGTH: &str = "text_length";

/// `text_slice(text, from, to)`: the bytes between two positions.
pub const TEXT_SLICE: &str = "text_slice";

/// `text_byte(text, position)`: the byte at a position, as a number from 0 to 255.
pub const TEXT_BYTE: &str = "text_byte";

/// `int_text(number)`: the decimal digits of an `Int64`, as a text (part 20 §20.2). The magnitude is
/// taken as an unsigned value rather than as a positive `Int64`, so the whole range converts,
/// including the value whose magnitude does not fit one.
pub const INT_TEXT: &str = "int_text";

/// `float_text(number)`: the decimal form of a `Float64`, as a text (part 20 §20.2). The form is the
/// one the bootstrap comparison stands on, so it is measured against that and not chosen: the
/// shortest digits that read back as the same value, with a decimal point and a zero on an integral
/// value.
pub const FLOAT_TEXT: &str = "float_text";

/// `float_parse(text)`: the nearest `Float64` to the decimal a text holds, or `none` when the text
/// is not a number (part 20 §20.2). The counterpart of `float_text`, and the reason it exists is
/// the lexer: a decimal payload becomes a value, and the nearest float is what a correctly rounded
/// conversion answers - the mantissa divided by a power of ten is not that, and disagrees with the
/// correctly rounded answer on about one decimal string in twelve.
pub const FLOAT_PARSE: &str = "float_parse";

/// `spawn(f)`: puts a call of `f` on the queue and answers the task (part 13 §13.4).
pub const SPAWN: &str = "spawn";

/// `join(task)`: runs the queue until that task has finished (part 13 §13.4).
pub const JOIN: &str = "join";

/// `cancel(task)`: skips a task that has not started (part 13 §13.4).
pub const CANCEL: &str = "cancel";

/// `await(task)`: in a task body, lets the queue run while that task has not finished
/// (part 13 §13.4).
pub const AWAIT: &str = "await";

/// `sleep(milliseconds)`: gives the queue a turn and comes back when that much time has passed
/// (part 13 §13.5.6).
pub const SLEEP: &str = "sleep";

/// `channel(capacity)`: a queue of values with a capacity, which tasks send to and receive from
/// (part 13 §13.5.7).
pub const CHANNEL: &str = "channel";

/// `send(channel, value)`: puts a value on a channel, waiting while it is full.
pub const SEND: &str = "send";

/// `receive(channel)`: takes the next value, waiting while the channel is empty, and answers
/// `none` once it is closed and empty.
pub const RECEIVE: &str = "receive";

/// `close(channel)`: says no more values will be sent.
pub const CLOSE_CHANNEL: &str = "close";

/// `stream(channel)`: the receive-only view of a channel, which a task reads from and cannot
/// send to or close (part 13 §13.5.9).
pub const STREAM: &str = "stream";

/// `next(stream)`: takes the next value of a stream, waiting while it has none, and answers
/// `none` once the channel behind it is closed and empty.
pub const NEXT: &str = "next";

/// `with_timeout(milliseconds, operation)`: runs the operation as a task of its own and answers
/// its result, or `none` when the time is out and the task has been asked to stop
/// (part 13 §13.5.10).
pub const WITH_TIMEOUT: &str = "with_timeout";

/// `group()`: an empty group of tasks (part 13 §13.4.7).
pub const GROUP: &str = "group";

/// `spawn_in(group, f)`: puts a call on the queue as a member of a group.
pub const SPAWN_IN: &str = "spawn_in";

/// `join_group(group)`: runs the queue until every member has finished.
pub const JOIN_GROUP: &str = "join_group";

/// `cancel_group(group)`: asks every member to stop.
pub const CANCEL_GROUP: &str = "cancel_group";

/// `group_live(group)`: how many members have not finished.
pub const GROUP_LIVE: &str = "group_live";

/// `write_text(file, text)`: writes at the handle's position.
pub const WRITE_TEXT: &str = "write_text";

/// `write_bytes(file, bytes)`: writes bytes at the handle's position, each one a whole number from
/// 0 to 255. Bytes and not a text, because an object file is bytes and a text is a sequence of
/// characters, which cannot hold every byte there is.
pub const WRITE_BYTES: &str = "write_bytes";

/// `read_bytes(path)`: the bytes of the file the path names, or `none` when it cannot be read
/// (part 20 §20.5). Bytes and not text, because a compiler reads bytes and decides what they mean.
pub const READ_BYTES: &str = "read_bytes";

/// `push(items, item)`: a new list with `item` after the elements of `items`
/// (part 07 §7.2). A value operation, not a mutation.
pub const PUSH: &str = "push";

/// The builtins that are not declared in the program, with their arity.
/// The names `builtin_arity` answers for, in one place a test can read.
///
/// The checker written in YEV keeps its own copy of these names, because a program in YEV cannot call
/// into this file. A copy is a claim until something compares the two, so
/// `compiler/tests/bootstrap_checker.rs` reads this list and the checker's list and holds them equal
/// in both directions. A name added to `builtin_arity` and not to this list is not caught here; a test
/// below pins the count so that adding one is a change to a number rather than a silent widening.
/// The standard library's type names, in one place a test can read.
///
/// The checker in YEV keeps its own copy, because a program in YEV cannot call into this file, and
/// `compiler/tests/bootstrap_checker.rs` holds the two lists equal in both directions.
pub fn standard_type_names() -> &'static [&'static str] {
    &["Vector", "Map", "Set", "Channel", "Stream"]
}

pub fn builtin_function_names() -> &'static [&'static str] {
    &[
        "print",
        "some",
        "ok",
        "err",
        "range",
        "len",
        "get",
        "has",
        "keys",
        "values",
        "subsequence",
        "panic",
        "assert",
        "open",
        "create",
        "read_text",
        "text_length",
        "text_slice",
        "text_byte",
        "int_text",
        "float_text",
        "float_parse",
        "spawn",
        "join",
        "cancel",
        "await",
        "sleep",
        "channel",
        "send",
        "receive",
        "close",
        "stream",
        "next",
        "with_timeout",
        "group",
        "spawn_in",
        "join_group",
        "cancel_group",
        "group_live",
        "write_text",
        "write_bytes",
        "read_bytes",
        "push",
    ]
}

pub fn builtin_arity(name: &str) -> Option<Option<usize>> {
    match name {
        PRINT => Some(None),
        SOME | OK | ERR => Some(Some(1)),
        RANGE => Some(Some(2)),
        LEN => Some(Some(1)),
        GET | HAS => Some(Some(2)),
        KEYS | VALUES => Some(Some(1)),
        SUBSEQUENCE => Some(Some(3)),
        PUSH => Some(Some(2)),
        OPEN | CREATE | READ_TEXT | PANIC | TEXT_LENGTH | SPAWN | JOIN | CANCEL | AWAIT | SLEEP
        | JOIN_GROUP | CANCEL_GROUP | GROUP_LIVE => Some(Some(1)),
        GROUP => Some(Some(0)),
        SPAWN_IN | SEND => Some(Some(2)),
        CHANNEL | RECEIVE | CLOSE_CHANNEL | STREAM | NEXT => Some(Some(1)),
        WITH_TIMEOUT => Some(Some(2)),
        TEXT_SLICE => Some(Some(3)),
        TEXT_BYTE => Some(Some(2)),
        INT_TEXT => Some(Some(1)),
        FLOAT_TEXT => Some(Some(1)),
        FLOAT_PARSE => Some(Some(1)),
        READ_BYTES => Some(Some(1)),
        ASSERT => Some(Some(2)),
        WRITE_TEXT => Some(Some(2)),
        WRITE_BYTES => Some(Some(2)),
        _ => None,
    }
}

/// What a builtin answers, for the ones whose result does not depend on their arguments.
///
/// The lowering used to keep this knowledge as a chain of arms, one per builtin, and a builtin
/// missing from that chain was a refusal that depended on where the expression sat rather than on
/// the program: `let v: Float64 = float_parse(t) ?? 0.0;` ran and did not build. The registry is
/// where a builtin's name already lives, so the answer to "what does this answer" belongs beside
/// the answer to "how many arguments does it take", and a name added here is one the lowering knows
/// without a second list.
///
/// The builtins whose result depends on their arguments - `some`, `get`, `keys`, `values`, `push`,
/// `subsequence` - are not here and cannot be: their answer is a function of what they are given,
/// which is a walk of the arguments rather than a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinResult {
    /// `print` and `write_text`: the call answers nothing.
    Unit,
    /// A text: `read_text`, `text_slice`, `int_text`, `float_text`.
    Text,
    /// A whole number: `text_length`, `text_byte`, `len`.
    Int,
    /// Whether a map holds a key.
    Bool,
    /// A handle to an open file.
    File,
    /// A range of positions.
    Range,
    /// A number read from a text, or none when the text is not one.
    OptionalFloat,
    /// A file's bytes, or none when the file is not there.
    OptionalBytes,
}

/// The builtins whose answer does not depend on their arguments, and what each answers.
///
/// A table rather than a `match`, because a table can be walked: a test can ask it which builtins
/// answer an optional and hold every one of them to a program that falls back on it, which a
/// `match` cannot answer. The entries are the constants above, so a name spelled wrong is a name
/// the registry does not hold rather than a second spelling that agrees with nothing.
pub const BUILTIN_RESULTS: &[(&str, BuiltinResult)] = &[
    (PRINT, BuiltinResult::Unit),
    (WRITE_TEXT, BuiltinResult::Unit),
    (WRITE_BYTES, BuiltinResult::Unit),
    (OPEN, BuiltinResult::File),
    (CREATE, BuiltinResult::File),
    (READ_TEXT, BuiltinResult::Text),
    (TEXT_SLICE, BuiltinResult::Text),
    (INT_TEXT, BuiltinResult::Text),
    (FLOAT_TEXT, BuiltinResult::Text),
    (TEXT_LENGTH, BuiltinResult::Int),
    (TEXT_BYTE, BuiltinResult::Int),
    (LEN, BuiltinResult::Int),
    (HAS, BuiltinResult::Bool),
    (RANGE, BuiltinResult::Range),
    (FLOAT_PARSE, BuiltinResult::OptionalFloat),
    (READ_BYTES, BuiltinResult::OptionalBytes),
];

/// What a builtin answers, or `None` when its answer depends on its arguments or it is not one.
pub fn builtin_result(name: &str) -> Option<BuiltinResult> {
    BUILTIN_RESULTS
        .iter()
        .find(|(builtin, _)| *builtin == name)
        .map(|(_, result)| *result)
}

/// What the checker learned that the interpreter needs: the type of each
/// arithmetic expression, keyed by the source range it covers.
#[derive(Debug)]
pub struct Checked {
    /// Every arithmetic expression's type, so a fixed width is enforced at run time.
    pub arithmetic: HashMap<(usize, usize), Type>,
    /// The type of every expression, keyed by the source range it covers. The spelling is the one
    /// the local lines of the lowering form use - both are `Type::written` - because a table that
    /// spelled a type its own way would drift from the form it is read beside.
    pub types: HashMap<(usize, usize), Type>,
    /// The ranges at which two expressions were recorded with different types. Empty on every
    /// program the corpus has: the day the key space stops being clean is the day this says so,
    /// rather than the day a lowering reads the type of a different expression.
    pub shared_spans: Vec<(usize, usize)>,
    /// What the checker noticed without refusing the program (part 10 YEV-FLOW-03).
    pub warnings: Vec<Warning>,
    /// The patterns the checker read as a case of an enum rather than as a binding,
    /// keyed by where the pattern starts: the interpreter needs the same reading.
    pub case_patterns: HashMap<usize, String>,
    /// What each bracket literal builds, keyed by where the literal starts.
    pub literal_kinds: HashMap<usize, Literal>,
    /// The method each method call reaches, keyed by where the call starts: the
    /// interpreter cannot tell a field from a method, because a value carries no
    /// type at run time.
    pub method_calls: HashMap<usize, String>,
    /// The dictionary each call to a generic function passes, keyed by where the call
    /// starts: the type each `where`-constrained parameter was bound to, so a method
    /// call on a `T` inside the body reaches the method of the type the call named
    /// (part 07 §7.4 YEV-TYPE-18). Empty for a call that passes none.
    pub dictionaries: HashMap<usize, Vec<(String, String)>>,
    /// The functions whose body may suspend: a wait is a statement of the function, or a
    /// call to a function that may suspend is one. The interpreter pushes a frame for a
    /// call to one of these instead of running it to its end (part 13 §13.5.1).
    pub may_suspend: std::collections::HashSet<String>,
    /// The anonymous functions whose body may suspend, keyed by where the anonymous
    /// function is written. A closure carries its body with it, so this is how the
    /// interpreter knows a call through a value pushes a frame (part 13 §13.5.1).
    pub suspending_lambdas: std::collections::HashSet<usize>,
    /// The type each name an `extension` writes stands for, by the name as written:
    /// `Int` and `Int64` are one type, and a method is registered under the one name
    /// every call site reaches it by.
    pub canonical_types: HashMap<String, String>,
}

/// What a bracket literal builds, which the checker decides and the interpreter needs:
/// the same `[1, 2]` is a list, an array or a set according to the type its place
/// wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literal {
    /// A `List<T>`.
    List,
    /// An `Array<T, N>`.
    Array,
    /// A `Set<T>`.
    Set,
    /// A `Map<K, V>`: a bracket literal written where a map is wanted, which is how a map of no
    /// entries is written.
    Map,
}

/// A condition the checker reports without refusing the program.
#[derive(Clone, Debug)]
pub struct Warning {
    /// The warning's stable code.
    pub code: &'static str,
    /// What it says.
    pub message: String,
    /// Where it points.
    pub span: Span,
}

impl Warning {
    /// Render the warning for a terminal, the way an error is rendered.
    pub fn render(&self, source: &Source) -> String {
        Diagnostic::new(Phase::Resolve, self.code, self.message.clone(), self.span)
            .render_as("warning", source)
    }
}

/// Check a resolved program.
pub fn check(program: &Program) -> Result<Checked, Diagnostic> {
    let (checked, errors) = check_in(program, &std::collections::HashMap::new(), "");
    first(checked, errors)
}

/// The first error a walk that collected them all found, for a caller that answers one.
fn first(checked: Option<Checked>, errors: Vec<Diagnostic>) -> Result<Checked, Diagnostic> {
    match checked {
        Some(checked) => Ok(checked),
        None => Err(errors
            .into_iter()
            .next()
            .expect("a walk with nothing checked found an error")),
    }
}

/// Check a program, knowing which module each declaration belongs to: a method of a
/// private extension is reachable only in the module that declares it, and that needs the
/// module a function was written in rather than the shape of its name.
pub fn check_in(
    program: &Program,
    modules: &std::collections::HashMap<String, String>,
    entry: &str,
) -> (Option<Checked>, Vec<Diagnostic>) {
    let mut checker = Checker::new();
    checker.modules = modules.clone();
    checker.entry = entry.to_string();
    if let Err(diagnostic) = checker.check_program(program) {
        checker.errors.push(diagnostic);
    }
    if !checker.errors.is_empty() {
        return (None, checker.errors);
    }
    (
        Some(Checked {
            arithmetic: checker.arithmetic,
            types: checker.types,
            shared_spans: checker.shared_spans,
            warnings: checker.warnings,
            case_patterns: checker.case_patterns,
            literal_kinds: checker.literal_kinds,
            method_calls: checker.method_calls,
            dictionaries: checker.dictionaries,
            canonical_types: checker.canonical_types,
            may_suspend: checker.may_suspend,
            suspending_lambdas: checker.suspending_lambdas,
        }),
        Vec::new(),
    )
}

/// Where a type is written, which decides what may be written there (part 11 §11.5).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A field, a return type, an element type: a resource type is not written here.
    Elsewhere,
    /// A `let` or a `var`: a resource type is written here.
    Binding,
    /// A parameter: a borrow of a resource is written here.
    Parameter,
}

/// What a binding that holds a handle knows about it (part 11 §11.5).
#[derive(Clone, Debug)]
struct FileState {
    /// How many loops enclosed the `let` that bound it.
    loop_depth: usize,
    /// The name the handle was moved into, when it has been moved.
    moved_to: Option<String>,
}

/// A function's type: what it takes and what it returns.
#[derive(Clone)]
struct Signature {
    params: Vec<Type>,
    result: Type,
    /// The type parameters the declaration introduces, by name (part 07 §7.4).
    type_params: Vec<String>,
    /// The `where` clauses it declares: the parameter, the trait it is constrained to
    /// and that trait's arguments (part 07 §7.4 YEV-TYPE-18).
    where_clauses: Vec<(String, String, Vec<Type>)>,
}

/// The element type a type the language builds yields through `Iterable<T>`
/// (part 10 §10.3): a list, a vector, an array and a set yield their element, a map its
/// keys, and a range its numbers.
fn builtin_iterable(found: &Type) -> Option<Type> {
    match found {
        Type::List(element) => Some((**element).clone()),
        Type::Array(element, _) => Some((**element).clone()),
        Type::Set(element) => Some((**element).clone()),
        Type::Map(key, _) => Some((**key).clone()),
        Type::Range => Some(Type::Int(crate::types::Width::W64)),
        _ => None,
    }
}

/// What a declared trait looks like to the checker: the type parameters it takes, in
/// order, and the methods it declares.
#[derive(Clone)]
struct TraitInfo {
    params: Vec<String>,
    methods: Vec<(String, Signature)>,
}

/// What a declared enum looks like to the checker.
#[derive(Clone)]
struct EnumInfo {
    cases: Vec<CaseInfo>,
}

/// One case of an enum: its name and the types of the fields it carries.
#[derive(Clone)]
struct CaseInfo {
    name: String,
    fields: Vec<(String, Type)>,
}

struct Checker {
    /// Every error the walk found, in the order it found them. The walk does not stop at the
    /// first: a person fixing a file wants all of them, not one per build.
    errors: Vec<Diagnostic>,
    /// The functions the program declares, by name: an overload set has more than one,
    /// told apart by how many arguments it takes (part 08 §8.4).
    functions: HashMap<String, Vec<Signature>>,
    /// The enums the program declares, by name.
    enums: HashMap<String, EnumInfo>,
    /// The structs and records the program declares, by name.
    structs: HashMap<String, Vec<(String, Type)>>,
    /// What the checker noticed without refusing the program.
    warnings: Vec<Warning>,
    /// The patterns that name a case rather than binding a name.
    case_patterns: HashMap<usize, String>,
    /// What each bracket literal builds.
    literal_kinds: HashMap<usize, Literal>,
    /// The methods each type declares, by the type's name as it is written.
    methods: HashMap<String, HashMap<String, Signature>>,
    /// The module that declared each method, and whether its extension says `pub`
    /// (part 05 §5.6): a method of a private extension is reachable only where it is
    /// declared.
    method_owner: HashMap<(String, String), (String, bool)>,
    /// The module whose declarations are being checked.
    current_module: String,
    /// The module each declaration belongs to, as the linker recorded it.
    modules: HashMap<String, String>,
    /// The module the build starts from, which owns the top-level statements.
    entry: String,
    /// The trait methods each type implements, by type, then by method: the trait that
    /// declares it and its signature. More than one entry is the ambiguity the
    /// resolver refuses at the implementation and the checker refuses at the call.
    trait_methods: HashMap<String, HashMap<String, Vec<(String, Signature)>>>,
    /// The method each method call reaches, keyed by where the call starts.
    method_calls: HashMap<usize, String>,
    /// The dictionary each call to a generic function passes, keyed by where the
    /// call starts.
    dictionaries: HashMap<usize, Vec<(String, String)>>,
    /// The traits the file declares: their type parameters and their methods, with
    /// `Self` standing for the implementing type (part 07 §7.4 YEV-TYPE-18, part 10
    /// §10.3).
    traits: HashMap<String, TraitInfo>,
    /// What the type being checked may do with its type parameters: the parameter,
    /// the trait its `where` clause grants and that trait's arguments.
    where_clauses: HashMap<String, (String, Vec<Type>)>,
    /// The type `Self` stands for while a trait's own signatures are resolved.
    self_type: Option<Type>,
    /// The (type, trait) pairs the file implements, so a call site can tell whether a
    /// `where` clause is satisfied (YEV-TYPE-18).
    /// The arguments each implementation writes, by type and trait: `Numbers` and
    /// `Iterable` hold `Int64` here (part 10 §10.3).
    implemented: HashMap<(String, String), Vec<String>>,
    /// The type each written name stands for, by the name as written.
    canonical_types: HashMap<String, String>,
    /// Each scope maps a name to its type. Narrowed bindings live in their own
    /// scope, so leaving the branch restores the optional type.
    scopes: Vec<HashMap<String, Type>>,
    /// The type parameters in scope while a generic declaration is resolved
    /// (part 07 §7.4 YEV-TYPE-16).
    type_params: Vec<String>,
    /// The type the function being checked returns, and `None` at the top level.
    returns: Option<Type>,
    /// The function being checked, for the diagnostic that names it.
    function: Option<String>,
    /// What each binding that holds a handle knows: the loop it was declared inside, and
    /// the name it was moved into. Keyed by the scope the name was bound in and the name,
    /// so an inner `let` that shadows a name is a different binding and cannot clear what
    /// the outer one records (part 11 §11.5).
    file_state: HashMap<(usize, String), FileState>,
    /// How many loops enclose the statement being checked. A move into a loop body from
    /// outside it would release the handle when the turn ends, so it is refused.
    loop_depth: usize,
    arithmetic: HashMap<(usize, usize), Type>,
    /// The type of every expression, under the range it covers: the lowering reads a type it
    /// cannot work out for itself, and the range is the one key both sides already hold.
    types: HashMap<(usize, usize), Type>,
    /// The ranges a second type arrived at, so a shared range is a fact and not a silent overwrite.
    shared_spans: Vec<(usize, usize)>,
    /// Whether the `match` at this source position leaves the function on every
    /// path, keyed by where the statement starts. The exhaustiveness check is what
    /// knows it, and the return analysis reads it instead of guessing from the arms.
    matches_that_leave: HashMap<usize, bool>,
    /// The functions whose body may suspend (part 13 §13.5.1).
    may_suspend: std::collections::HashSet<String>,
    /// The functions written `@deprecated("...")`, with the message the attribute carries: the
    /// name of one of them may not be used, and every use is refused where it is written
    /// (part 14 §14.1).
    deprecated: std::collections::HashMap<String, String>,
    /// The functions declared `async`, which may be called only from a function that may
    /// suspend itself (part 13 §13.5).
    asynchronous: std::collections::HashSet<String>,
    /// Where the call that is a whole statement starts, while that statement is checked: a
    /// call to a function that may suspend is allowed there and nowhere else.
    statement_call: Option<usize>,
    /// Whether the body being checked may suspend: a wait written in it, or a call to a
    /// function or a value that may suspend (part 13 §13.5.1).
    body_suspends: bool,
    /// Whether the body being checked can keep a frame, which is what makes a call to a
    /// function that may suspend legal in it: a task body and a body that may suspend
    /// can, and the program itself cannot (part 13 §13.5.1).
    body_can_suspend: bool,
    /// The anonymous functions whose body may suspend, keyed by where they are written
    /// (part 13 §13.5.1).
    suspending_lambdas: std::collections::HashSet<usize>,
}

/// The module a declaration belongs to, given the name the merged program knows it by.
fn module_of(name: &str) -> &str {
    match name.rsplit_once("::") {
        Some((module, _)) => module,
        None => "",
    }
}

impl Checker {
    fn new() -> Self {
        Self {
            errors: Vec::new(),
            functions: HashMap::new(),
            enums: HashMap::new(),
            structs: HashMap::new(),
            warnings: Vec::new(),
            case_patterns: HashMap::new(),
            literal_kinds: HashMap::new(),
            methods: HashMap::new(),
            method_owner: HashMap::new(),
            current_module: String::new(),
            modules: HashMap::new(),
            entry: String::new(),
            type_params: Vec::new(),
            trait_methods: HashMap::new(),
            method_calls: HashMap::new(),
            dictionaries: HashMap::new(),
            traits: HashMap::new(),
            where_clauses: HashMap::new(),
            self_type: None,
            implemented: HashMap::new(),
            canonical_types: HashMap::new(),
            scopes: vec![HashMap::new()],
            returns: None,
            function: None,
            file_state: HashMap::new(),
            loop_depth: 0,
            arithmetic: HashMap::new(),
            types: HashMap::new(),
            shared_spans: Vec::new(),
            matches_that_leave: HashMap::new(),
            may_suspend: std::collections::HashSet::new(),
            deprecated: std::collections::HashMap::new(),
            asynchronous: std::collections::HashSet::new(),
            statement_call: None,
            body_suspends: false,
            body_can_suspend: false,
            suspending_lambdas: std::collections::HashSet::new(),
        }
    }

    // ------------------------------------------------------------- the program

    /// Read a declaration's attributes: a name the language does not know is refused, and
    /// Every use of a deprecated function's name is refused where the name is written, and the
    /// diagnostic is the message the attribute carries: this language writes no warnings, so a
    /// deprecation is a refusal and says what to use instead (part 14 §14.1). The name inside the
    /// deprecated function itself is not a use, so a function that calls or returns itself is not
    /// refused for doing so.
    fn deprecated_use(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let Some(message) = self.deprecated.get(name) else {
            return Ok(());
        };
        if self.function.as_deref() == Some(name) {
            return Ok(());
        }
        // The rule is about the declaration the identifier resolves to, not about the letters
        // in it: a local or a parameter of the same name is a different name, and the language's
        // own scoping says so (part 14 §14.1).
        if self.lookup(name).is_some() {
            return Ok(());
        }
        Err(Diagnostic::new(
            Phase::Resolve,
            "YEV3152",
            format!("`{name}` is deprecated: {message}"),
            span,
        ))
    }

    /// `@deprecated("...")` answers the message it carries so a call can name it. Every other
    /// attribute in the registry is refused for now with the phase that will give it a meaning,
    /// rather than accepted and ignored (part 14 §14.1, §14.6).
    fn attribute(
        &self,
        attributes: &[Attribute],
        on_type: bool,
    ) -> Result<Option<String>, Diagnostic> {
        let mut message = None;
        let mut written: Vec<&str> = Vec::new();
        for attribute in attributes {
            // One rule for every attribute in the registry: an attribute written twice on one
            // declaration is refused, whether or not writing it twice would have said the same
            // thing twice (part 14 §14.1).
            if written.contains(&attribute.name.as_str()) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3153",
                    format!(
                        "`@{}` is written twice on one declaration, and an attribute written twice is the same attribute written twice",
                        attribute.name
                    ),
                    attribute.span,
                ));
            }
            written.push(attribute.name.as_str());
            // Each attribute in the registry belongs to a kind of declaration, and one written on
            // the other kind is refused rather than read as if it applied (part 14 §14.1).
            let belongs_to_a_type = matches!(attribute.name.as_str(), "derive" | "reflect");
            if on_type != belongs_to_a_type {
                let place = if belongs_to_a_type {
                    "a type"
                } else {
                    "a function"
                };
                let written = if on_type { "a type" } else { "a function" };
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3157",
                    format!(
                        "`@{}` is written on {place}, and this one is written on {written}: an attribute that applied to the other kind would say nothing about this declaration",
                        attribute.name
                    ),
                    attribute.span,
                ));
            }
            match attribute.name.as_str() {
                "deprecated" => {
                    let Some(AttributeArgument::Text(text)) = attribute.argument.clone() else {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3151",
                            "`@deprecated` carries the message a use of the name is refused with, written between the parentheses: `@deprecated(\"use load_v2\")`"
                                .to_string(),
                            attribute.span,
                        ));
                    };
                    message = Some(text);
                }
                // `@derive(Eq)` is expanded into a function before the program is checked, so
                // the registry's part is that the comparison it names is one this subset
                // generates and that it is written as a name (part 14 §14.4).
                "derive" => match attribute.argument.clone() {
                    Some(AttributeArgument::Name(name)) if name == DERIVED_EQUALITY => {}
                    _ => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3154",
                            format!(
                                "`@derive` names the comparison it generates, and the one this subset generates is `{DERIVED_EQUALITY}`: write `@derive({DERIVED_EQUALITY})`"
                            ),
                            attribute.span,
                        ));
                    }
                },
                // `@reflect` asks for the type's description to be emitted, and what it asks for
                // is the declaration it is written on, so it carries nothing (part 14 §14.3).
                "reflect" => {
                    if attribute.argument.is_some() {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3158",
                            "`@reflect` carries nothing between its parentheses: what it asks for is the type it is written on".to_string(),
                            attribute.span,
                        ));
                    }
                }
                // `@test` marks a function as one the test runner calls. It carries nothing: the
                // function it is written on is the whole statement.
                "test" => {
                    if attribute.argument.is_some() {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3171",
                            "`@test` carries nothing between its parentheses: what a test needs is its name and its body, and a label beside them would be a second name".to_string(),
                            attribute.span,
                        ));
                    }
                }
                other => {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3150",
                        format!(
                            "`@{other}` is not an attribute this language has, and the ones it has are `deprecated`, `derive`, `reflect` and `test`; an attribute nobody reads is a comment that looks like a rule"
                        ),
                        attribute.span,
                    ));
                }
            }
        }
        Ok(message)
    }

    fn check_program(&mut self, program: &Program) -> Result<(), Diagnostic> {
        // A program's entry point is its top-level statements, and a `main` function is never
        // called: a program that declares one tells its author the opposite, and a program made of
        // nothing but that function would run to completion and print nothing. One rule covers both
        // shapes, and it is here rather than in the lowering so that `yev run` and `yev lower`
        // refuse the same program with the same code (part 05 §5.6).
        for declaration in program.functions() {
            if declaration.name == "main" {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3167",
                    "a program's entry point is its top-level statements, and a `main` function is never called: name it something else, because a program that declares one is a program that claims an entry point it does not have".to_string(),
                    declaration.name_span,
                ));
            }
        }
        // Which functions may suspend is worked out before any body is checked, because a
        // call to one of them pushes a frame and the interpreter needs the whole answer
        // rather than what has been checked so far (part 13 §13.5.1).
        let (suspends, asynchronous) = may_suspend_set(program);
        self.may_suspend = suspends;
        self.asynchronous = asynchronous;
        // An attribute is given its meaning here, before any body runs: the registry is closed,
        // so a name the language does not know is refused rather than ignored, and the one
        // attribute this subset implements is a rule about calls (part 14 §14.1).
        for declaration in program.functions() {
            let message = self.attribute(&declaration.attributes, false)?;
            if let Some(message) = message {
                self.deprecated.insert(declaration.name.clone(), message);
            }
            // A test is called by a runner that knows nothing about it but its name: it takes no
            // arguments and answers nothing, so a runner can call it and a person can read it.
            if declaration
                .attributes
                .iter()
                .any(|attribute| attribute.name == "test")
            {
                let answers_nothing = match &declaration.return_type {
                    None => true,
                    Some(written) => written.name == "Unit" && written.args.is_empty(),
                };
                if !declaration.params.is_empty() || !answers_nothing {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3172",
                        format!(
                            "`@test` is written on `{}`, which takes {} parameter{} or answers something: a test is a function that takes nothing and answers nothing, so the runner can call it",
                            crate::link::written_name(&declaration.name),
                            declaration.params.len(),
                            if declaration.params.len() == 1 { "" } else { "s" }
                        ),
                        declaration.name_span,
                    ));
                }
            }
        }
        for declaration in program.structs() {
            self.attribute(&declaration.attributes, true)?;
        }
        // Every type is registered by name first, so a field can name a type the
        // file declares after it.
        for declaration in program.enums() {
            self.enums
                .insert(declaration.name.clone(), EnumInfo { cases: Vec::new() });
        }
        for declaration in program.structs() {
            self.structs.insert(declaration.name.clone(), Vec::new());
        }
        for declaration in program.enums() {
            let mut cases = Vec::new();
            for case in &declaration.cases {
                let mut fields = Vec::new();
                for field in &case.fields {
                    fields.push((field.name.clone(), self.resolve_type(&field.annotation)?));
                }
                cases.push(CaseInfo {
                    name: case.name.clone(),
                    fields,
                });
            }
            self.enums
                .insert(declaration.name.clone(), EnumInfo { cases });
        }
        for declaration in program.structs() {
            let mut fields = Vec::new();
            for field in &declaration.fields {
                fields.push((field.name.clone(), self.resolve_type(&field.annotation)?));
            }
            self.structs.insert(declaration.name.clone(), fields);
        }

        // A trait's own signatures are resolved with `Self` standing for the
        // implementing type, so a `where` clause can hand them to a type parameter
        // with `Self` replaced by that parameter (YEV-TYPE-18).
        for declaration in program.traits() {
            self.self_type = Some(Type::Param("Self".to_string()));
            let params: Vec<String> = declaration
                .type_params
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            self.type_params = params.clone();
            let mut methods = Vec::new();
            for method in &declaration.methods {
                let mut params = Vec::new();
                for param in &method.params {
                    let syntax = param
                        .annotation
                        .as_ref()
                        .expect("the parser asks for a type");
                    params.push(self.resolve_parameter_type(syntax)?);
                }
                let result = match &method.return_type {
                    Some(syntax) => self.resolve_type(syntax)?,
                    None => Type::Unit,
                };
                methods.push((
                    method.name.clone(),
                    Signature {
                        params,
                        result,
                        type_params: Vec::new(),
                        where_clauses: Vec::new(),
                    },
                ));
            }
            self.self_type = None;
            self.type_params.clear();
            self.traits
                .insert(declaration.name.clone(), TraitInfo { params, methods });
        }

        for function in program.functions() {
            // A type parameter's name is a name the body reads as a type, so it cannot
            // be a type the language already has, and one name binds one type
            // (YEV-TYPE-16).
            for (index, (name, span)) in function.type_params.iter().enumerate() {
                if name == "Self"
                    || crate::types::numeric_from_name(name).is_some()
                    || matches!(
                        name.as_str(),
                        "Bool"
                            | "String"
                            | "Unit"
                            | "Option"
                            | "Result"
                            | "List"
                            | "Vector"
                            | "Array"
                            | "Map"
                            | "Set"
                            | "Range"
                            | "Decimal"
                    )
                    || self.structs.contains_key(name)
                    || self.enums.contains_key(name)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3084",
                        format!(
                            "`{name}` is a type the language already has, so it cannot name a type parameter"
                        ),
                        *span,
                    ));
                }
                if function.type_params[..index]
                    .iter()
                    .any(|(earlier, _)| earlier == name)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3085",
                        format!(
                            "`{name}` is declared twice as a type parameter of `{}`, and one name binds one type",
                            function.name
                        ),
                        *span,
                    ));
                }
            }
            self.type_params = function
                .type_params
                .iter()
                .map(|(name, _)| name.clone())
                .collect();
            let mut params = Vec::new();
            for param in &function.params {
                let syntax = param
                    .annotation
                    .as_ref()
                    .expect("the parser asks for a type");
                params.push(self.resolve_parameter_type(syntax)?);
            }
            let result = match &function.return_type {
                Some(syntax) => self.resolve_type(syntax)?,
                None => Type::Unit,
            };
            // A type parameter that appears in no parameter's type has nothing to
            // infer it from, so the declaration is the defect (YEV-TYPE-17).
            for (name, span) in &function.type_params {
                let mentioned = params.iter().any(|param| mentions(param, name));
                if !mentioned {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3073",
                        format!(
                            "`{name}` appears in no parameter of `{}`, so a call has nothing to infer it from",
                            function.name
                        ),
                        *span,
                    ));
                }
            }
            // A clause constrains a parameter the declaration introduces, to a trait
            // the file declares, and one parameter carries one clause (YEV-TYPE-18).
            let mut clauses: Vec<(String, String, Vec<Type>)> = Vec::new();
            for clause in &function.where_clauses {
                if !function
                    .type_params
                    .iter()
                    .any(|(name, _)| name == &clause.parameter)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3081",
                        format!(
                            "`{}` is not a type parameter of `{}`, so `where` cannot constrain it",
                            clause.parameter, function.name
                        ),
                        clause.parameter_span,
                    ));
                }
                if !self.traits.contains_key(&clause.trait_name) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3082",
                        format!(
                            "`{}` is not a trait the file declares, and a `where` clause names one",
                            crate::link::written_name(&clause.trait_name)
                        ),
                        clause.trait_span,
                    ));
                }
                if clauses
                    .iter()
                    .any(|(parameter, _, _)| parameter == &clause.parameter)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3083",
                        format!(
                            "`{}` already has a `where` clause, and a parameter is constrained by one trait",
                            clause.parameter
                        ),
                        clause.parameter_span,
                    ));
                }
                // The trait's arguments have to be as many as it declares, and each one
                // is a type the declaration can name (part 10 §10.3).
                let declared = self
                    .traits
                    .get(&clause.trait_name)
                    .expect("the trait was found above")
                    .params
                    .len();
                if declared != clause.trait_args.len() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3086",
                        format!(
                            "`{}` takes {} type argument{} and this clause gives {}",
                            clause.trait_name,
                            declared,
                            if declared == 1 { "" } else { "s" },
                            clause.trait_args.len()
                        ),
                        clause.trait_span,
                    ));
                }
                let mut arguments = Vec::new();
                for argument in &clause.trait_args {
                    arguments.push(self.resolve_type(argument)?);
                }
                clauses.push((
                    clause.parameter.clone(),
                    clause.trait_name.clone(),
                    arguments,
                ));
            }
            self.functions
                .entry(function.name.clone())
                .or_default()
                .push(Signature {
                    params,
                    result,
                    type_params: self.type_params.clone(),
                    where_clauses: clauses,
                });
            self.type_params.clear();
        }

        for (type_name, declaration, method) in program.methods() {
            let extended = self.resolve_type(&crate::ast::TypeSyntax {
                borrow: None,
                name: type_name.to_string(),
                name_span: declaration.type_span,
                args: Vec::new(),
                tuple: None,
                length: None,
                output: None,
                optional: false,
                span: declaration.type_span,
            })?;
            // `Self` in a method's own signature is the type the extension adds to
            // (part 09 YEV-OBJ-09).
            self.self_type = Some(extended.clone());
            let mut params = Vec::new();
            for param in &method.params {
                let syntax = param
                    .annotation
                    .as_ref()
                    .expect("the parser asks for a type");
                params.push(self.resolve_parameter_type(syntax)?);
            }
            let result = match &method.return_type {
                Some(syntax) => self.resolve_type(syntax)?,
                None => Type::Unit,
            };
            self.self_type = None;
            self.canonical_types
                .insert(type_name.to_string(), extended.internal());
            match &declaration.trait_name {
                Some((trait_name, _)) => {
                    self.implemented.insert(
                        (extended.internal(), trait_name.clone()),
                        declaration
                            .trait_args
                            .iter()
                            .filter_map(|argument| self.resolve_type(argument).ok())
                            .map(|argument| argument.internal())
                            .collect(),
                    );
                    self.trait_methods
                        .entry(extended.internal())
                        .or_default()
                        .entry(method.name.clone())
                        .or_default()
                        .push((
                            trait_name.clone(),
                            Signature {
                                params,
                                result,
                                type_params: Vec::new(),
                                where_clauses: Vec::new(),
                            },
                        ));
                }
                None => {
                    self.method_owner.insert(
                        (extended.internal(), method.name.clone()),
                        (declaration.module.clone(), declaration.public),
                    );
                    self.methods.entry(extended.internal()).or_default().insert(
                        method.name.clone(),
                        Signature {
                            params,
                            result,
                            type_params: Vec::new(),
                            where_clauses: Vec::new(),
                        },
                    );
                }
            }
        }

        for statement in program.statements() {
            self.current_module = self.entry.clone();
            self.step(statement);
        }

        for function in program.functions() {
            self.current_module = self
                .modules
                .get(&function.name)
                .cloned()
                .unwrap_or_else(|| module_of(&function.name).to_string());
            // The declaration's own signature, chosen from its overload set by the
            // number of parameters it declares (part 08 §8.4).
            let signature = self
                .functions
                .get(&function.name)
                .and_then(|set| {
                    set.iter()
                        .find(|signature| signature.params.len() == function.params.len())
                })
                .expect("every function has a signature")
                .clone();
            let scope: HashMap<String, Type> = function
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(signature.params.iter().cloned())
                .collect();
            self.scopes.push(scope);
            self.returns = Some(signature.result.clone());
            self.function = Some(function.name.clone());
            // A body that may suspend can keep a frame, which is what makes a call to a
            // function that may suspend legal in it (part 13 §13.5.1).
            self.body_can_suspend = self.may_suspend.contains(&function.name);
            // A body may name its own type parameters in an annotation, `var out:
            // List<U> = []`, so they are in scope while the body is checked
            // (part 07 §7.4 YEV-TYPE-16).
            self.type_params = signature.type_params.clone();
            self.where_clauses = signature
                .where_clauses
                .iter()
                .map(|(parameter, trait_name, arguments)| {
                    (parameter.clone(), (trait_name.clone(), arguments.clone()))
                })
                .collect();
            // `requires` is checked where the parameters are in scope, and `ensures`
            // where they are and `result` is the value the function returns (part 12
            // §12.8).
            for clause in &function.requires {
                self.check_expr(clause, Some(&Type::Bool))?;
            }
            let mut ensures_scope = self.scopes.pop().expect("the parameter scope");
            if signature.result != Type::Unit {
                ensures_scope.insert("result".to_string(), signature.result.clone());
            }
            for clause in &function.ensures {
                if signature.result == Type::Unit {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3108",
                        format!(
                            "`ensures` says what the value the function returns has to satisfy, and `{}` returns nothing",
                            function.name
                        ),
                        clause.span(),
                    ));
                }
                self.scopes.push(ensures_scope.clone());
                let checked = self.check_expr(clause, Some(&Type::Bool));
                self.scopes.pop();
                checked?;
            }
            self.scopes.push(ensures_scope);
            for statement in &function.body {
                self.step(statement);
            }
            if signature.result != Type::Unit
                && !always_returns(&function.body, &self.matches_that_leave)
            {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3024",
                    format!(
                        "`{}` declares `-> {}` but can reach its end without a `return`",
                        function.name, signature.result
                    ),
                    function.name_span,
                ));
            }
            self.returns = None;
            self.function = None;
            self.body_can_suspend = false;
            self.type_params.clear();
            self.where_clauses.clear();
            self.scopes.pop();
        }

        for (type_name, declaration, method) in program.methods() {
            // The signature is registered under the type the written name stands for,
            // so an `extension Int` is the same type as `Int64` (YEV-TYPE-18's
            // dispatch is per type, not per spelling).
            let canonical = self
                .canonical_types
                .get(type_name)
                .cloned()
                .unwrap_or_else(|| type_name.to_string());
            let signature = match &declaration.trait_name {
                Some((trait_name, _)) => self
                    .trait_methods
                    .get(&canonical)
                    .and_then(|methods| methods.get(&method.name))
                    .and_then(|list| {
                        list.iter()
                            .find(|(declared_by, _)| declared_by == trait_name)
                            .map(|(_, signature)| signature.clone())
                    }),
                None => self
                    .methods
                    .get(&canonical)
                    .and_then(|methods| methods.get(&method.name))
                    .cloned(),
            }
            .expect("every method has a signature");
            let scope: HashMap<String, Type> = method
                .params
                .iter()
                .map(|param| param.name.clone())
                .zip(signature.params.iter().cloned())
                .collect();
            self.scopes.push(scope);
            self.returns = Some(signature.result.clone());
            self.function = Some(format!("{type_name}.{}", method.name));
            for statement in &method.body {
                self.step(statement);
            }
            if signature.result != Type::Unit
                && !always_returns(&method.body, &self.matches_that_leave)
            {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3024",
                    format!(
                        "`{}` declares `-> {}` but can reach its end without a `return`",
                        method.name, signature.result
                    ),
                    method.name_span,
                ));
            }
            self.returns = None;
            self.function = None;
            self.scopes.pop();
        }
        Ok(())
    }

    // ---------------------------------------------------------- statements

    fn check_stmt(&mut self, statement: &Stmt) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Let {
                name,
                annotation,
                value,
                ..
            } => {
                let expected = match annotation {
                    Some(syntax) => match self.resolve_binding_type(syntax) {
                        Ok(written) => Some(written),
                        Err(diagnostic) => {
                            self.scopes
                                .last_mut()
                                .expect("there is always a scope")
                                .insert(name.clone(), Type::Error);
                            return Err(diagnostic);
                        }
                    },
                    None => None,
                };
                let outer = self.statement_call;
                if let Expr::Call { span, .. } = value {
                    self.statement_call = Some(span.start);
                }
                let checked = self.check_expr(value, expected.as_ref());
                self.statement_call = outer;
                let found = match checked {
                    Ok(found) => found,
                    // The name is bound to what a failed check answers, so the statements
                    // after this one read a name whose value failed rather than a name the
                    // program never wrote: one error, not an undefined name as well.
                    Err(diagnostic) => {
                        self.scopes
                            .last_mut()
                            .expect("there is always a scope")
                            .insert(name.clone(), Type::Error);
                        return Err(diagnostic);
                    }
                };
                // A type the user wrote is a claim about the value, and an expression whose
                // check failed is not evidence for it: the annotation is reported through the
                // same mismatch a wrong value is, because a code carries one condition.
                if found == Type::Error {
                    if let Some(written) = expected.as_ref() {
                        return Err(mismatch(written, &Type::Error, value.span()));
                    }
                }
                if let Type::Ref(_, _) = found {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3102",
                        "a borrow lives for the call it is passed to, so `&File` is written on a parameter and nowhere else: not on a binding, a return type, a field or an element of another type".to_string(),
                        value.span(),
                    ));
                }
                if found == Type::File {
                    let here = self.scopes.len().saturating_sub(1);
                    self.file_state.insert(
                        (here, name.clone()),
                        FileState {
                            loop_depth: self.loop_depth,
                            moved_to: None,
                        },
                    );
                    if let Expr::Var { name: source, .. } = value {
                        if self.lookup(source).is_some_and(|held| *held == Type::File) {
                            self.record_move(source, name, value.span())?;
                        }
                    }
                }
                self.scopes
                    .last_mut()
                    .expect("there is always a scope")
                    .insert(name.clone(), found);
                Ok(())
            }
            Stmt::Assign { name, value, .. } => {
                let expected = self.lookup(name).cloned();
                match expected {
                    Some(expected) => {
                        let found = self.check_expr(value, Some(&expected))?;
                        // A handle assigned to a name is a second owner unless the name
                        // is the binding in this very scope and the value is a handle
                        // opened here: anything else would leave the scope that owns it
                        // (part 11 §11.5).
                        if found == Type::File {
                            if let Expr::Var { name: source, .. } = value {
                                self.record_move(source, name, value.span())?;
                            }
                            let here = self
                                .scopes
                                .last()
                                .is_some_and(|scope| scope.contains_key(name));
                            let opens = matches!(
                                value,
                                Expr::Call { callee, .. } if callee == OPEN || callee == CREATE
                            );
                            if !(here && opens) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3096",
                                    "a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                                    value.span(),
                                ));
                            }
                        }
                        Ok(())
                    }
                    // The resolver reports a name that is not declared; a program
                    // that reaches here has one, so this cannot happen.
                    None => Ok(()),
                }
            }
            Stmt::Expr(expr) => {
                let outer = self.statement_call;
                if let Expr::Call { span, .. } = expr {
                    self.statement_call = Some(span.start);
                }
                let checked = self.check_expr(expr, None);
                self.statement_call = outer;
                checked?;
                Ok(())
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.check_expr(cond, Some(&Type::Bool))?;
                let narrowings = self.narrowing(cond);
                self.scopes.push(narrowings.then_branch);
                for statement in then_branch {
                    self.step(statement);
                }
                self.scopes.pop();
                if let Some(branch) = else_branch {
                    self.scopes.push(narrowings.else_branch);
                    match branch {
                        ElseBranch::Block(statements) => {
                            for statement in statements {
                                self.step(statement);
                            }
                        }
                        ElseBranch::If(nested) => self.step(nested),
                    }
                    self.scopes.pop();
                }
                Ok(())
            }
            Stmt::While { cond, body, .. } => {
                self.check_expr(cond, Some(&Type::Bool))?;
                self.scopes.push(HashMap::new());
                self.loop_depth += 1;
                for statement in body {
                    self.step(statement);
                }
                self.loop_depth -= 1;
                self.scopes.pop();
                Ok(())
            }
            Stmt::Return { value, span } => {
                let expected = self.returns.clone().unwrap_or(Type::Unit);
                match value {
                    Some(expr) => {
                        self.check_expr(expr, Some(&expected))?;
                    }
                    None => {
                        if expected != Type::Unit {
                            return Err(mismatch(&expected, &Type::Unit, *span));
                        }
                    }
                }
                Ok(())
            }
            Stmt::For {
                item,
                item_span,
                iterable,
                body,
                span,
            } => {
                let _ = (item_span, span);
                let iterated = self.check_expr(iterable, None)?;
                let element = match &iterated {
                    Type::List(element) => (**element).clone(),
                    Type::Array(element, _) => (**element).clone(),
                    Type::Set(item) => (**item).clone(),
                    Type::Map(key, _) => (**key).clone(),
                    Type::Range => Type::Int(crate::types::Width::W64),
                    // A type that implements `Iterable<T>` is walked through its own
                    // `items` method (part 10 §10.3): the element type is the trait's
                    // argument, from the clause when the type is a parameter and from
                    // the implementation's own signature when it is a concrete type.
                    Type::Param(parameter) => match self.where_clauses.get(parameter) {
                        Some((trait_name, arguments))
                            if trait_name == "Iterable" && arguments.len() == 1 =>
                        {
                            arguments[0].clone()
                        }
                        _ => {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3087",
                                format!(
                                    "`{parameter}` has no `where` clause granting `Iterable<T>`, so a `for` loop cannot walk it"
                                ),
                                iterable.span(),
                            ));
                        }
                    },
                    other => {
                        if let Some(methods) = self.trait_methods.get(&other.internal()) {
                            if let Some(list) = methods.get("items") {
                                if let Some((_, signature)) =
                                    list.iter().find(|(declared, _)| declared == "Iterable")
                                {
                                    if let Type::List(element) = &signature.result {
                                        let element = (**element).clone();
                                        self.scopes
                                            .push([(item.clone(), element)].into_iter().collect());
                                        self.loop_depth += 1;
                                        for statement in body {
                                            self.step(statement);
                                        }
                                        self.loop_depth -= 1;
                                        self.scopes.pop();
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3035",
                            format!("`{other}` is not something a `for` loop can walk: it walks a `List<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` and a `Range`"),
                            iterable.span(),
                        ));
                    }
                };
                let _ = span;
                self.scopes
                    .push([(item.clone(), element)].into_iter().collect());
                self.loop_depth += 1;
                for statement in body {
                    self.step(statement);
                }
                self.loop_depth -= 1;
                self.scopes.pop();
                Ok(())
            }
            Stmt::Guard {
                condition,
                otherwise,
                span,
            } => {
                self.check_expr(condition, Some(&Type::Bool))?;
                // The `else` block has to leave the function: a guard whose else falls
                // through would let the rest of the body run on a condition that did not
                // hold (part 10 §10.1).
                self.scopes.push(HashMap::new());
                for statement in otherwise {
                    self.step(statement);
                }
                self.scopes.pop();
                if !always_returns(otherwise, &self.matches_that_leave)
                    && !leaves_otherwise(otherwise)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3092",
                        "the `else` of a `guard` has to leave the function, with `return`, `break` or `continue`".to_string(),
                        otherwise.first().map(|statement| statement.span()).unwrap_or(*span),
                    ));
                }
                // What held when the guard passed holds for the rest of the scope.
                let narrowings = self.narrowing(condition);
                self.scopes.push(narrowings.then_branch);
                Ok(())
            }
            Stmt::Defer { body, .. } => {
                self.scopes.push(HashMap::new());
                for statement in body {
                    self.step(statement);
                }
                self.scopes.pop();
                Ok(())
            }
            Stmt::Loop { body, .. } => {
                self.scopes.push(HashMap::new());
                self.loop_depth += 1;
                for statement in body {
                    self.step(statement);
                }
                self.loop_depth -= 1;
                self.scopes.pop();
                Ok(())
            }
            Stmt::Break(_) | Stmt::Continue(_) => Ok(()),
            Stmt::Match { value, arms, span } => {
                // A `match` that was refused is counted as leaving the function, so the return
                // analysis does not report the same mistake again as a missing `return`.
                let outcome = self.check_match(value, arms, *span);
                if outcome.is_err() {
                    self.matches_that_leave.insert(span.start, true);
                }
                outcome
            }
            Stmt::Block { stmts, .. } => {
                self.scopes.push(HashMap::new());
                for statement in stmts {
                    self.step(statement);
                }
                self.scopes.pop();
                Ok(())
            }
        }
    }

    /// A `match`: every arm is checked against the matched type, every case is
    /// covered or there is a wildcard, a case that appears twice is a warning, and
    /// an arm after a wildcard can never run (part 10 YEV-FLOW-01 to YEV-FLOW-03).
    fn check_match(
        &mut self,
        value: &Expr,
        arms: &[crate::ast::MatchArm],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let matched = self.check_expr(value, None)?;
        // A case an unguarded arm matches is covered. A guarded arm may not run, so
        // it covers nothing, and a case an unguarded arm already covered cannot be
        // matched again (part 10 YEV-FLOW-01 to YEV-FLOW-03).
        let mut covered: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut catch_all = false;
        for arm in arms {
            if catch_all {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3036",
                    "this arm can never run: an earlier arm already matches every value it could"
                        .to_string(),
                    arm.span,
                ));
            }
            let guarded = arm.guard.is_some();
            let mut scope: HashMap<String, Type> = HashMap::new();
            let case = match &arm.pattern {
                Pattern::Wildcard(_) => {
                    catch_all = !guarded;
                    None
                }
                Pattern::Binding { name, .. } => match self.case_of(&matched, name).cloned() {
                    // A bare name that is a case of the matched enum is that case;
                    // any other bare name binds the whole value (part 10 §10.2).
                    Some(case) => {
                        self.case_patterns
                            .insert(arm.pattern.span().start, case.name.clone());
                        if !case.fields.is_empty() {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3038",
                                format!(
                                    "case `{name}` carries {} field{}, and this pattern names {}",
                                    case.fields.len(),
                                    if case.fields.len() == 1 { "" } else { "s" },
                                    0
                                ),
                                arm.pattern.span(),
                            ));
                        }
                        Some(case)
                    }
                    None => {
                        scope.insert(name.clone(), matched.clone());
                        catch_all = !guarded;
                        None
                    }
                },
                Pattern::Case {
                    name,
                    name_span,
                    bindings,
                    ..
                } => {
                    let case = self.case_of(&matched, name).cloned().ok_or_else(|| {
                        Diagnostic::new(
                            Phase::Resolve,
                            "YEV3037",
                            format!("`{name}` is not a case of `{matched}`"),
                            *name_span,
                        )
                    })?;
                    if bindings.len() != case.fields.len() {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3038",
                            format!(
                                "case `{name}` carries {} field{}, and this pattern names {}",
                                case.fields.len(),
                                if case.fields.len() == 1 { "" } else { "s" },
                                bindings.len()
                            ),
                            arm.pattern.span(),
                        ));
                    }
                    for (binding, (_, field_type)) in bindings.iter().zip(case.fields.iter()) {
                        if let Some(binding) = binding {
                            scope.insert(binding.clone(), field_type.clone());
                        }
                    }
                    Some(case)
                }
            };
            if let Some(case) = &case {
                if covered.contains(&case.name) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3036",
                        "this arm can never run: an earlier arm already matches every value it could"
                            .to_string(),
                        arm.span,
                    ));
                }
                if seen.contains(&case.name) {
                    self.warnings.push(Warning {
                        code: "YEV3047",
                        message: format!(
                            "case `{}` is matched twice in this `match`; only a guard tells the two arms apart",
                            case.name
                        ),
                        span: arm.pattern.span(),
                    });
                }
                seen.push(case.name.clone());
                if !guarded {
                    covered.push(case.name.clone());
                }
            }
            self.scopes.push(scope);
            if let Some(guard) = &arm.guard {
                self.check_expr(guard, Some(&Type::Bool))?;
            }
            for statement in &arm.body {
                self.step(statement);
            }
            self.scopes.pop();
        }
        if let Type::Enum(name) = &matched {
            if !catch_all {
                let cases = self
                    .enums
                    .get(name)
                    .map(|info| info.cases.clone())
                    .unwrap_or_default();
                let missing: Vec<String> = cases
                    .into_iter()
                    .map(|case| case.name)
                    .filter(|case| !covered.contains(case))
                    .collect();
                if !missing.is_empty() {
                    // The function's return analysis reads a `match` that leaves no case out as
                    // one that leaves the function; this one is already refused, so it is
                    // counted as leaving rather than reported again as a missing `return`.
                    self.matches_that_leave.insert(span.start, true);
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3039",
                        format!(
                            "this `match` does not cover `{}`: it has no arm for {}",
                            crate::link::written_name(name),
                            missing
                                .iter()
                                .map(|case| crate::link::written_name(case).to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        span,
                    ));
                }
            }
        }
        // Whether this `match` leaves the function on every path, for the return
        // analysis: every case covered, and every arm returning.
        let covers_everything = catch_all
            || match &matched {
                Type::Enum(name) => self
                    .enums
                    .get(name)
                    .map(|info| info.cases.iter().all(|case| covered.contains(&case.name)))
                    .unwrap_or(false),
                _ => false,
            };
        let leaves = covers_everything
            && !arms.is_empty()
            && arms
                .iter()
                .all(|arm| always_returns(&arm.body, &self.matches_that_leave));
        self.matches_that_leave.insert(span.start, leaves);
        Ok(())
    }

    /// The enum a name belongs to, when the name is a case that carries no fields.
    fn bare_case(
        &self,
        name: &str,
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Option<Type>, Diagnostic> {
        // The context can name the enum, exactly as it does for a case that carries
        // fields, so `let x: First = Shared;` is not ambiguous.
        if let Some(Type::Enum(wanted)) = expected {
            if let Some(info) = self.enums.get(wanted) {
                if info
                    .cases
                    .iter()
                    .any(|case| case.name == name && case.fields.is_empty())
                {
                    return Ok(Some(Type::Enum(wanted.clone())));
                }
            }
        }
        let mut owners: Vec<&String> = self
            .enums
            .iter()
            .filter(|(_, info)| {
                info.cases
                    .iter()
                    .any(|case| case.name == name && case.fields.is_empty())
            })
            .map(|(enum_name, _)| enum_name)
            .collect();
        owners.sort();
        match owners.len() {
            0 => Ok(None),
            1 => Ok(Some(Type::Enum(owners[0].clone()))),
            _ => Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3041",
                format!(
                    "`{}` is a case of more than one enum, so the type it builds has to come from somewhere: write the type, as in `let x: {} = {};`",
                    crate::link::written_name(name),
                    crate::link::written_name(owners[0].as_str()),
                    crate::link::written_name(name)
                ),
                span,
            )),
        }
    }

    /// The case an enum type declares under this name.
    fn case_of(&self, matched: &Type, name: &str) -> Option<&CaseInfo> {
        let Type::Enum(enum_name) = matched else {
            return None;
        };
        self.enums
            .get(enum_name)?
            .cases
            .iter()
            .find(|case| case.name == name)
    }

    /// The bindings an `if` condition proves inside its branches.
    ///
    /// One shape is enough for the rule part 07 YEV-TYPE-05 states: `x != none`
    /// proves `x` is present in the branch it guards, and `x == none` proves it in
    /// the other branch. A value that is optional and never checked is never used
    /// as its inner type, which is what the rule forbids.
    fn narrowing(&self, cond: &Expr) -> Narrowings {
        let mut narrowings = Narrowings::default();
        let Expr::Binary { op, lhs, rhs, .. } = cond else {
            return narrowings;
        };
        let (name, narrowed_op) = match (op, &**lhs, &**rhs) {
            (BinOp::NotEq, Expr::Var { name, .. }, Expr::None(_)) => (name, BinOp::NotEq),
            (BinOp::NotEq, Expr::None(_), Expr::Var { name, .. }) => (name, BinOp::NotEq),
            (BinOp::Eq, Expr::Var { name, .. }, Expr::None(_)) => (name, BinOp::Eq),
            (BinOp::Eq, Expr::None(_), Expr::Var { name, .. }) => (name, BinOp::Eq),
            _ => return narrowings,
        };
        let Some(found) = self.lookup(name) else {
            return narrowings;
        };
        let Some(inner) = found.inner().cloned() else {
            return narrowings;
        };
        let binding = [(name.clone(), inner)].into_iter().collect();
        match narrowed_op {
            BinOp::NotEq => narrowings.then_branch = binding,
            _ => narrowings.else_branch = binding,
        }
        narrowings
    }

    // --------------------------------------------------------- expressions

    /// Check an expression, with the type the context expects when there is one, and record the
    /// type it answered under the range it covers. A program the checker refuses records nothing
    /// useful, which is why the table is only read for a program that compiled.
    fn check_expr(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        let ty = self.check_expr_inner(expr, expected)?;
        let span = expr.span();
        let key = (span.start, span.end);
        match self.types.get(&key) {
            // The same expression checked twice - a generic body at two types, say - is a range
            // two expressions answer at, and a table read by range cannot say which one is meant.
            Some(seen) if *seen != ty => self.shared_spans.push(key),
            Some(_) => {}
            None => {
                self.types.insert(key, ty.clone());
            }
        }
        Ok(ty)
    }

    /// The body of `check_expr`, which records nothing: the recording is one place, in the caller.
    fn check_expr_inner(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        match expr {
            Expr::Int(magnitude, span) => {
                let magnitude = u128::try_from(*magnitude)
                    .expect("a literal's magnitude is written without a sign");
                return self.integer_literal(magnitude, false, *span, expected);
            }
            Expr::Float(value, span) => return self.float_literal(*value, false, *span, expected),
            Expr::IntTyped {
                type_name, span, ..
            }
            | Expr::FloatTyped {
                type_name, span, ..
            } => {
                let found = self
                    .type_of_suffix(type_name)
                    .expect("the lexer checked the suffix name");
                return self.require(found, expected, *span);
            }
            // An anonymous function's type is the function type of its signature, and
            // its body is checked with the parameter types bound (part 08 §8.5).
            Expr::Lambda(lambda) => {
                // An anonymous function copies every name it can see (part 08 §8.5), so
                // a resource in scope would be copied out of the scope that owns it.
                if self
                    .scopes
                    .iter()
                    .rev()
                    .any(|scope| scope.values().any(|found| *found == Type::TaskGroup))
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3137",
                        "a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared".to_string(),
                        lambda.span,
                    ));
                }
                if self.scopes.iter().rev().any(|scope| {
                    scope
                        .values()
                        .any(|found| matches!(found, Type::File | Type::Ref(_, _)))
                }) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3096",
"a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                        lambda.span,
                    ));
                }
                let mut inputs = Vec::new();
                let mut scope = HashMap::new();
                for param in &lambda.params {
                    let syntax = param
                        .annotation
                        .as_ref()
                        .expect("the parser asks for a type");
                    let found = self.resolve_parameter_type(syntax)?;
                    scope.insert(param.name.clone(), found.clone());
                    inputs.push(found);
                }
                let output = match &lambda.return_type {
                    Some(syntax) => self.resolve_type(syntax)?,
                    None => Type::Unit,
                };
                self.scopes.push(scope);
                let saved_returns = self.returns.clone();
                let saved_function = self.function.clone();
                self.returns = Some(output.clone());
                self.function = Some(crate::diagnostic::ANONYMOUS.to_string());
                // An anonymous function's body is a body a frame can keep: it is what a
                // task body is written as (part 13 §13.4.1). Whether it may suspend is
                // what its body turns out to do, and its type says so, so a call through
                // the value is a call the checker can see (part 13 §13.5.1).
                let saved_suspends = self.body_suspends;
                let saved_can_suspend = self.body_can_suspend;
                self.body_suspends = false;
                self.body_can_suspend = true;
                for statement in &lambda.body {
                    self.step(statement);
                }
                let suspends = self.body_suspends;
                self.body_suspends = saved_suspends;
                self.body_can_suspend = saved_can_suspend;
                if suspends {
                    self.suspending_lambdas.insert(lambda.span.start);
                }
                if output != Type::Unit && !always_returns(&lambda.body, &self.matches_that_leave) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3024",
                        format!(
                            "`{}` declares `-> {output}` but can reach its end without a `return`",
                            crate::diagnostic::ANONYMOUS
                        ),
                        lambda.span,
                    ));
                }
                self.returns = saved_returns;
                self.function = saved_function;
                self.scopes.pop();
                return self.require(
                    Type::Function(inputs, Box::new(output), suspends),
                    expected,
                    lambda.span,
                );
            }
            Expr::None(span) => {
                return match expected {
                    Some(found) if found.is_optional() => Ok(found.clone()),
                    _ => Err(cannot_infer("`none`", *span)),
                };
            }
            Expr::Unary {
                op: UnOp::Neg,
                operand,
                span,
            } => {
                // A negated literal takes the type the context expects, so that
                // `-128` is an `Int8` in an `Int8` place.
                if let Some(magnitude) = integer_literal_magnitude(operand) {
                    return self.integer_literal(magnitude, true, *span, expected);
                }
                if let Some(value) = float_literal_value(operand) {
                    return self.float_literal(value, true, *span, expected);
                }
                let found = self.check_expr(operand, expected)?;
                if found == Type::Error {
                    return Ok(Type::Error);
                }
                if !found.is_numeric() || matches!(found, Type::UInt(_)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3019",
                        format!("`-` cannot be applied to `{found}`"),
                        *span,
                    ));
                }
                self.record(*span, found.clone());
                return self.require(found, expected, *span);
            }
            Expr::Try { value, span } => {
                // `?` is the propagation YEV-ERR-03 asks for: the function's own
                // signature already says it may fail, so the error travels as a value
                // (part 12 §12.8).
                let found = self.check_expr(value, None)?;
                let Type::Result(inside, error) = found.clone() else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3105",
                        format!("`?` needs a `Result`, and this is `{found}`"),
                        *span,
                    ));
                };
                let returns = self.returns.clone().unwrap_or(Type::Unit);
                let Type::Result(_, their_error) = &returns else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3107",
                        format!(
                            "`?` returns the error it finds, so the function has to return a `Result`, and this one returns `{returns}`"
                        ),
                        *span,
                    ));
                };
                if **their_error != *error {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3106",
                        format!(
                            "`?` returns the error `{error}`, and this function returns `{returns}`: the two have to be one type"
                        ),
                        *span,
                    ));
                }
                return Ok(*inside);
            }
            Expr::Borrow {
                mutable,
                value,
                span,
            } => {
                // A borrow lends a handle: it does not move it, and it does not copy it
                // (part 11 §11.5).
                let lent = self.check_expr(value, None)?;
                if lent != Type::File {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3101",
                        format!(
                            "`{lent}` is not something a borrow lends: every other value is a copy, and borrowing a copy changes nothing, so `&` is written before a resource"
                        ),
                        *span,
                    ));
                }
                return Ok(Type::Ref(Box::new(lent), *mutable));
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                // A call is one use of the name, refused like every other use of it.
                self.deprecated_use(callee, *span)?;
                // A call that may suspend pushes a frame, and the frame below resumes at the
                // statement after it: the call is a statement of its own and cannot be part
                // of a bigger expression (part 13 §13.5.2). The property belongs to the
                // value as well as to the name: a binding whose type says the function may
                // suspend is a call that may suspend, whether the value came from a
                // declaration or from an anonymous function (part 13 §13.5.1).
                let through_value = matches!(
                    self.lookup(callee.as_str()),
                    Some(Type::Function(_, _, true))
                );
                let suspends = self.may_suspend.contains(callee.as_str())
                    || through_value
                    // `sleep`, `send` and `receive` are waits with no function behind them, so
                    // they are these whatever the program declares (part 13 §13.5.6, §13.5.7).
                    || matches!(callee.as_str(), SLEEP | SEND | RECEIVE | NEXT | WITH_TIMEOUT);
                if suspends && self.statement_call != Some(span.start) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3140",
                        format!(
                            "`{callee}` may suspend, and a call that may suspend is a statement of its own: a task suspends between statements, so the value it answers has nowhere to go inside a bigger expression"
                        ),
                        *span,
                    ));
                }
                // A call that may suspend may be written only in a body that can keep a
                // frame: a task body, or a body that may suspend itself (part 13 §13.5).
                // The keyword is not the test, because a body that waits makes its
                // function one of these whether or not the declaration says so.
                if suspends {
                    self.body_suspends = true;
                    if !self.body_can_suspend {
                        // What to change depends on why the body cannot keep a frame: a
                        // call through a value is one the checker cannot follow to a
                        // declaration, so the body says `async` and says it; the program
                        // has no declaration to say it on (part 13 §13.5.1).
                        let why = match (&self.function, through_value) {
                            (None, _) => "the program's own statements keep no frame"
                                .to_string(),
                            (Some(name), true) => format!(
                                "`{name}` does not declare `async`, and a call through a value is one the checker cannot follow to a declaration"
                            ),
                            (Some(name), false) => format!("`{name}` cannot suspend"),
                        };
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3141",
                            format!(
                                "`{callee}` may suspend, and {why}: a call that may suspend pushes a frame, and a body keeps one when it is a task body or is declared `async`"
                            ),
                            *span,
                        ));
                    }
                }
                // An exclusive borrow promises that nothing else is reading, so it is
                // not taken beside another borrow of the same handle; two shared borrows
                // promise nothing and are allowed (part 11 §11.5).
                let mut exclusive: Option<&str> = None;
                for argument in args {
                    if let Expr::Borrow {
                        mutable,
                        value: lent,
                        ..
                    } = &argument.value
                    {
                        if let Expr::Var { name, .. } = &**lent {
                            if *mutable {
                                exclusive = Some(name.as_str());
                            }
                        }
                    }
                }
                if let Some(name) = exclusive {
                    // Only borrows of that same handle count: an exclusive borrow of one
                    // handle beside a shared borrow of another is two promises about two
                    // values, and they do not meet (part 11 §11.5).
                    let times = args
                        .iter()
                        .filter(|argument| {
                            matches!(
                                &argument.value,
                                Expr::Borrow { value: lent, .. }
                                    if matches!(&**lent, Expr::Var { name: other, .. } if other == name)
                            )
                        })
                        .count();
                    if times > 1 {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3103",
                            format!(
                                "`{name}` is borrowed exclusively in this call, and an exclusive borrow promises that nothing else is reading it: take one `&mut` and no other borrow of it, or take shared borrows"
                            ),
                            *span,
                        ));
                    }
                }
                return self.check_call(callee, args, *span, expected);
            }
            Expr::CallValue { callee, args, span } => {
                return self.check_value_call(callee, args, *span, expected);
            }
            Expr::Cast {
                value,
                fallible,
                target,
                span,
            } => {
                let from = self.check_expr(value, None)?;
                let to = self.resolve_type(target)?;
                if !from.is_numeric() || !to.is_numeric() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3025",
                        format!(
                            "`as` converts between numeric types, and this converts `{from}` to `{to}`"
                        ),
                        *span,
                    ));
                }
                let found = if *fallible {
                    Type::Option(Box::new(to))
                } else {
                    to
                };
                return self.require(found, expected, *span);
            }
            Expr::Fallback {
                value,
                fallback,
                span,
            } => {
                let found = self.check_expr(value, None)?;
                let inner = match &found {
                    Type::Option(inner) => (**inner).clone(),
                    Type::Result(ok, _) => (**ok).clone(),
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3022",
                            format!("`??` needs an optional value on its left, and `{other}` is not optional"),
                            *span,
                        ));
                    }
                };
                self.check_expr(fallback, Some(&inner))?;
                return self.require(inner, expected, *span);
            }
            Expr::Map(entries, span) => {
                // A map takes its key and value types from the context, or from its
                // first entry when the context does not say.
                let (wanted_key, wanted_value) = match expected {
                    Some(Type::Map(key, value)) => (Some((**key).clone()), Some((**value).clone())),
                    _ => (None, None),
                };
                let (key_type, value_type) = match (wanted_key, wanted_value) {
                    (Some(key), Some(value)) => (key, value),
                    _ => match entries.first() {
                        Some((key, value)) => {
                            let key = self.check_expr(key, None)?;
                            let value = self.check_expr(value, None)?;
                            (key, value)
                        }
                        None => return Err(cannot_infer("an empty map", *span)),
                    },
                };
                self.require_key(&key_type, *span)?;
                for (key, value) in entries {
                    self.check_expr(key, Some(&key_type))?;
                    self.check_expr(value, Some(&value_type))?;
                }
                return self.require(
                    Type::Map(Box::new(key_type), Box::new(value_type)),
                    expected,
                    *span,
                );
            }
            Expr::List(items, span) => {
                // A bracket literal is a `List<T>` unless the context wants an
                // `Array<T, N>`, and then its length has to be the array's.
                // A bracket literal written where a map is wanted is a map, and it has to be one of
                // no entries: a map with entries is written as pairs, which is a different literal.
                if let Some(Type::Map(key, value)) = expected {
                    if items.is_empty() {
                        self.literal_kinds.insert(span.start, Literal::Map);
                        return Ok(Type::Map(key.clone(), value.clone()));
                    }
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3166",
                        format!(
                            "a bracket literal written where `Map<{}, {}>` is wanted is a map of no \
                             entries, and a map with entries is written as pairs: `[key: value, ...]`",
                            key, value
                        ),
                        *span,
                    ));
                }
                let wanted = match expected {
                    Some(Type::List(element)) => Some((**element).clone()),
                    Some(Type::Set(element)) => Some((**element).clone()),
                    Some(Type::Array(element, _)) => Some((**element).clone()),
                    _ => None,
                };
                let element = match (&wanted, items.first()) {
                    (Some(wanted), _) => wanted.clone(),
                    (None, Some(first)) => self.check_expr(first, None)?,
                    (None, None) => {
                        // The literal could be a list, a set or a map of no entries, so the message
                        // says what it is rather than naming one of the three.
                        return Err(cannot_infer("an empty bracket literal", *span));
                    }
                };
                self.refuse_group(&element, *span)?;
                if matches!(element, Type::File | Type::Ref(_, _)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3096",
                        "a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                        *span,
                    ));
                }
                for item in items {
                    self.check_expr(item, Some(&element))?;
                }
                let found = match expected {
                    Some(Type::Set(item)) => {
                        self.require_key(item, *span)?;
                        self.literal_kinds.insert(span.start, Literal::Set);
                        Type::Set(item.clone())
                    }
                    Some(Type::Array(_, length)) => {
                        if items.len() != *length {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3051",
                                format!(
                                    "this array holds {length} values, and this gives {}",
                                    items.len()
                                ),
                                *span,
                            ));
                        }
                        self.literal_kinds.insert(span.start, Literal::Array);
                        Type::Array(Box::new(element), *length)
                    }
                    _ => {
                        self.literal_kinds.insert(span.start, Literal::List);
                        Type::List(Box::new(element))
                    }
                };
                return self.require(found, expected, *span);
            }
            _ => {}
        }
        let found = self.infer(expr, expected)?;
        self.require(found, expected, expr.span())
    }

    /// A struct or an enum case being built. Returns `None` when the name is not a
    /// constructor, so the caller can go on to look for a function.
    fn construct(
        &mut self,
        name: &str,
        args: &[crate::ast::Arg],
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Option<Type>, Diagnostic> {
        if let Some(fields) = self.structs.get(name).cloned() {
            self.check_fields(name, &fields, args, span)?;
            return Ok(Some(Type::Struct(name.to_string())));
        }
        // An enum case: the enum comes from the expected type when the program states
        // one, and from the only enum that declares the case when it does not.
        let candidates: Vec<(String, CaseInfo)> = self
            .enums
            .iter()
            .filter_map(|(enum_name, info)| {
                info.cases
                    .iter()
                    .find(|case| case.name == name)
                    .map(|case| (enum_name.clone(), case.clone()))
            })
            .collect();
        let mut candidates = candidates;
        candidates.sort_by(|left, right| left.0.cmp(&right.0));
        let (enum_name, case) = match (candidates.len(), expected) {
            (0, _) => return Ok(None),
            (1, _) => candidates.into_iter().next().expect("one candidate"),
            (_, Some(Type::Enum(wanted))) => candidates
                .into_iter()
                .find(|(enum_name, _)| enum_name == wanted)
                .ok_or_else(|| {
                    Diagnostic::new(
                        Phase::Resolve,
                        "YEV3037",
                        format!("`{name}` is not a case of `{}`", Type::Enum(wanted.clone())),
                        span,
                    )
                })?,
            _ => {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3041",
                    format!(
                        "`{}` is a case of more than one enum, so the type it builds has to come from somewhere: write the type, as in `let x: {} = {};`",
                        crate::link::written_name(name),
                        crate::link::written_name(candidates[0].0.as_str()),
                        crate::link::written_name(name)
                    ),
                    span,
                ));
            }
        };
        self.check_fields(name, &case.fields, args, span)?;
        Ok(Some(Type::Enum(enum_name)))
    }

    /// The fields a construction fills, by name or in order.
    fn check_fields(
        &mut self,
        name: &str,
        fields: &[(String, Type)],
        args: &[crate::ast::Arg],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let named = args.iter().any(|arg| arg.name.is_some());
        if named {
            let mut given: Vec<&str> = Vec::new();
            for argument in args {
                let Some(field) = argument.name.as_deref() else {
                    continue;
                };
                if given.contains(&field) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3048",
                        format!("`{name}` is given the field `{field}` more than once"),
                        argument.name_span.unwrap_or(span),
                    ));
                }
                given.push(field);
            }
            for (field, field_type) in fields {
                let Some(argument) = args.iter().find(|arg| arg.name.as_deref() == Some(field))
                else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3042",
                        format!("`{name}` has a field `{field}`, and this does not fill it"),
                        span,
                    ));
                };
                self.check_expr(&argument.value, Some(field_type))?;
            }
            for argument in args {
                let known = argument
                    .name
                    .as_deref()
                    .is_some_and(|argument| fields.iter().any(|(field, _)| field == argument));
                if !known {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3046",
                        format!(
                            "`{name}` has no field `{}`",
                            argument.name.clone().unwrap_or_default()
                        ),
                        argument.name_span.unwrap_or(span),
                    ));
                }
            }
            return Ok(());
        }
        if args.len() != fields.len() {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3044",
                format!(
                    "`{name}` takes {} value{}, and this gives {}",
                    fields.len(),
                    if fields.len() == 1 { "" } else { "s" },
                    args.len()
                ),
                span,
            ));
        }
        for (argument, (_, field_type)) in args.iter().zip(fields.iter()) {
            self.check_expr(&argument.value, Some(field_type))?;
        }
        Ok(())
    }

    /// Whether a type can be a key: its equality has to hold for the value itself, and
    /// its value must not change while it is a key (part 07 YEV-TYPE-15).
    fn key_allowed(&self, found: &Type) -> bool {
        match found {
            Type::Error => true,
            Type::Bool | Type::Int(_) | Type::UInt(_) | Type::String | Type::Unit => true,
            Type::Option(inner) | Type::Set(inner) => self.key_allowed(inner),
            Type::Result(ok, error) => self.key_allowed(ok) && self.key_allowed(error),
            Type::Tuple(elements) => elements.iter().all(|element| self.key_allowed(element)),
            Type::Array(element, _) => self.key_allowed(element),
            Type::Struct(name) => self
                .structs
                .get(name)
                .is_some_and(|fields| fields.iter().all(|(_, field)| self.key_allowed(field))),
            Type::Enum(name) => self.enums.get(name).is_some_and(|info| {
                info.cases
                    .iter()
                    .all(|case| case.fields.iter().all(|(_, field)| self.key_allowed(field)))
            }),
            // A float's equality does not hold for `NaN`, a collection's value
            // changes, and a function has no equality at all, so none is a key. A type
            // parameter is not a key either: a key has to be a type the program names.
            Type::Float(_) | Type::List(_) | Type::Map(_, _) | Type::Range => false,
            Type::Function(_, _, _) | Type::File | Type::Ref(_, _) | Type::Task(_) => false,
            // A channel is a handle two tasks share: comparing two of them would compare where
            // they are, which is not what a program means (part 13 §13.5.7). A stream is the
            // same handle, read-only (part 13 §13.5.9).
            Type::Channel(_) | Type::Stream(_) | Type::TaskGroup => false,
            Type::Param(_) => false,
        }
    }

    /// Refuse a comparison of a value that holds a function: part 07 §7.9 gives a
    /// function no equality, so `==` and `!=` are refused rather than answering.
    fn require_equality(&self, found: &Type, span: Span) -> Result<(), Diagnostic> {
        if self.equality_allowed(found, &mut Vec::new()) {
            return Ok(());
        }
        // A type parameter is refused for its own reason: nothing about it is known
        // yet, so equality has to be granted by a `where` clause, and until then the
        // message says that rather than blaming a function the type does not hold.
        if let Type::Param(name) = found {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3078",
                format!(
                    "`{name}` cannot be compared: a type parameter has equality only when a `where` clause grants it, and `where` is not built yet"
                ),
                span,
            ));
        }
        if *found == Type::File {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3097",
                "`File` cannot be compared: a resource has no equality".to_string(),
                span,
            ));
        }
        if matches!(found, Type::Task(_)) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3133",
                format!(
                    "`{found}` cannot be compared: a task names a place in the queue, and the queue changes under it"
                ),
                span,
            ));
        }
        if *found == Type::TaskGroup {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3137",
                "a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared".to_string(),
                span,
            ));
        }
        Err(Diagnostic::new(
            Phase::Resolve,
            "YEV3057",
            format!("`{found}` cannot be compared: a value that holds a function has no equality"),
            span,
        ))
    }

    /// Whether `==` and `!=` are defined for a type: for every type but a function,
    /// and for a composite only when every part it compares has equality.
    fn equality_allowed(&self, found: &Type, seen: &mut Vec<String>) -> bool {
        match found {
            Type::Error => true,
            Type::Function(_, _, _) | Type::File | Type::Ref(_, _) | Type::Task(_) => false,
            Type::Channel(_) | Type::Stream(_) | Type::TaskGroup => false,
            Type::Option(inner) | Type::List(inner) | Type::Set(inner) => {
                self.equality_allowed(inner, seen)
            }
            Type::Array(element, _) => self.equality_allowed(element, seen),
            Type::Result(ok, error) => {
                self.equality_allowed(ok, seen) && self.equality_allowed(error, seen)
            }
            Type::Map(key, value) => {
                self.equality_allowed(key, seen) && self.equality_allowed(value, seen)
            }
            Type::Tuple(elements) => elements
                .iter()
                .all(|element| self.equality_allowed(element, seen)),
            Type::Struct(name) => {
                if seen.iter().any(|visited| visited == name) {
                    return true;
                }
                seen.push(name.clone());
                let allowed = self.structs.get(name).is_some_and(|fields| {
                    fields
                        .iter()
                        .all(|(_, field)| self.equality_allowed(field, seen))
                });
                seen.pop();
                allowed
            }
            Type::Enum(name) => {
                if seen.iter().any(|visited| visited == name) {
                    return true;
                }
                seen.push(name.clone());
                let allowed = self.enums.get(name).is_some_and(|info| {
                    info.cases.iter().all(|case| {
                        case.fields
                            .iter()
                            .all(|(_, field)| self.equality_allowed(field, seen))
                    })
                });
                seen.pop();
                allowed
            }
            Type::Bool
            | Type::Int(_)
            | Type::UInt(_)
            | Type::Float(_)
            | Type::String
            | Type::Unit
            | Type::Range => true,
            // A parameter is compared only when every type it may stand for is, and
            // that is what a `where` clause states; without one, no comparison.
            Type::Param(_) => false,
        }
    }

    /// Refuse a key type that cannot keep the rule of part 07 YEV-TYPE-15.
    fn require_key(&self, found: &Type, span: Span) -> Result<(), Diagnostic> {
        if self.key_allowed(found) {
            return Ok(());
        }
        Err(Diagnostic::new(
            Phase::Resolve,
            "YEV3054",
            format!(
                "`{found}` cannot be a key: a key's equality has to hold for the value itself, and its value cannot change"
            ),
            span,
        ))
    }

    /// The type of an expression, with the context that may settle a name that is a
    /// case of more than one enum.
    fn infer(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        match expr {
            Expr::Str(_, _) => Ok(Type::String),
            Expr::Tuple(items, span) => {
                // The elements take their types from the context when it names them,
                // and from their own values when it does not.
                let wanted = match expected {
                    Some(Type::Tuple(elements)) if elements.len() == items.len() => {
                        Some(elements.clone())
                    }
                    _ => None,
                };
                let mut found = Vec::with_capacity(items.len());
                for (position, item) in items.iter().enumerate() {
                    match &wanted {
                        Some(elements) => {
                            found.push(self.check_expr(item, Some(&elements[position]))?)
                        }
                        None => found.push(self.check_expr(item, None)?),
                    }
                }
                for element in &found {
                    self.refuse_group(element, *span)?;
                }
                if found
                    .iter()
                    .any(|element| matches!(element, Type::File | Type::Ref(_, _)))
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3096",
                        "a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                        *span,
                    ));
                }
                Ok(Type::Tuple(found))
            }
            Expr::Index { value, index, span } => {
                let collection = self.check_expr(value, None)?;
                self.check_expr(index, Some(&Type::Int(crate::types::Width::W64)))?;
                match &collection {
                    Type::List(element) => Ok((**element).clone()),
                    Type::Array(element, length) => {
                        // A position written as a number is checked here, whether it is
                        // too large or negative; one that is computed is checked when the
                        // program runs, because its value is not known before then.
                        if let Some(at) = constant_position(index) {
                            if at < 0 {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3094",
                                    format!(
                                        "`{collection}` has {length} values, and {at} is not a position: a position starts at 0"
                                    ),
                                    index.span(),
                                ));
                            }
                            if at as u128 >= *length as u128 {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3049",
                                    format!(
                                        "`{collection}` has {length} values, and this reads position {at}"
                                    ),
                                    index.span(),
                                ));
                            }
                        }
                        Ok((**element).clone())
                    }
                    other => {
                        let _ = span;
                        Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3053",
                            format!("`{other}` cannot be read by position"),
                            index.span(),
                        ))
                    }
                }
            }
            Expr::Element {
                value,
                index,
                index_span,
                ..
            } => {
                let owner = self.check_expr(value, None)?;
                if owner == Type::Error {
                    return Ok(Type::Error);
                }
                match &owner {
                    Type::Tuple(elements) => elements.get(*index).cloned().ok_or_else(|| {
                        Diagnostic::new(
                            Phase::Resolve,
                            "YEV3049",
                            format!(
                                "`{owner}` has {} values, and this reads position {index}",
                                elements.len()
                            ),
                            *index_span,
                        )
                    }),
                    other => Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3045",
                        format!("`{other}` has no fields{}", ""),
                        *index_span,
                    )),
                }
            }
            Expr::Bool(_, _) => Ok(Type::Bool),
            Expr::Var { name, span } => {
                // The name of a deprecated function is a use wherever it appears, so a program
                // cannot take the name and call it under another one (part 14 §14.1).
                self.deprecated_use(name, *span)?;
                match self.lookup(name) {
                Some(found) => {
                    // A handle has one owner, and a move is what changes it: the name
                    // it left is dead until it is bound again (part 11 §11.5).
                    if *found == Type::File {
                        if let Some(owner) = self.moved_owner(name) {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3099",
                                format!(
                                    "`{name}` was moved into `{owner}`, and a handle has one owner: read `{owner}`, or bind `{name}` again with `create` or `open`"
                                ),
                                *span,
                            ));
                        }
                    }
                    Ok(found.clone())
                }
                // A case that carries no fields is written without parentheses.
                None => match self.bare_case(name, *span, expected)? {
                    Some(found) => Ok(found),
                    // A function named by the program is a value of a function type.
                    // An overloaded name is not a value: a value has one type, and the
                    // name alone does not say which declaration (part 08 §8.4).
                    None if self
                        .functions
                        .get(name)
                        .is_some_and(|set| set.len() > 1) =>
                    {
                        Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3091",
                            format!(
                                "`{}` is declared more than once, so it is not a value: a value has one type, and the name alone does not say which declaration",
                                crate::link::written_name(name)
                            ),
                            *span,
                        ))
                    }
                    None => match self.functions.get(name).and_then(|set| set.first()) {
                        // A generic function is not a value: a value has one type, and
                        // a generic function has as many as its calls give it, so the
                        // name alone says nothing a value could hold.
                        Some(signature) if !signature.type_params.is_empty() => {
                            Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3079",
                                format!(
                                    "`{}` has a type parameter, so it is not a value: its type comes from a call, and a value has one type",
                                    crate::link::written_name(name)
                                ),
                                *span,
                            ))
                        }
                        // A function named by the program is a value whose type says
                        // whether it may suspend, so a call through a binding is a call
                        // the checker can still see the frame for (part 13 §13.5.1).
                        Some(signature) => Ok(Type::Function(
                            signature.params.clone(),
                            Box::new(signature.result.clone()),
                            self.may_suspend.contains(name),
                        )),
                        None => Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3005",
                            format!("undefined variable `{}`", crate::link::written_name(name)),
                            *span,
                        )),
                    },
                    },
                }
            }
            Expr::Field {
                value,
                name,
                name_span,
                ..
            } => {
                let owner = self.check_expr(value, None)?;
                // A field read from a value whose check failed answers `Error`: there is no
                // struct to look a field up in, and saying so would report the first mistake
                // a second time.
                if owner == Type::Error {
                    return Ok(Type::Error);
                }
                let Type::Struct(type_name) = &owner else {
                    // A case's field is not reached by name: the case a value is has to be
                    // known first, and only `match` asks that. Say so rather than sending the
                    // reader back to the declaration looking for a field that is not there.
                    let hint = match &owner {
                        Type::Enum(name) => {
                            // The sketch is the enum's own cases, so the line a reader copies is
                            // YEV that parses and checks: `..` is not syntax the language has.
                            let arms = self
                                .enums
                                .get(name)
                                .map(|info| {
                                    info.cases
                                        .iter()
                                        .map(|case| {
                                            if case.fields.is_empty() {
                                                format!("when {} {{ }}", case.name)
                                            } else {
                                                let bindings: Vec<String> = case
                                                    .fields
                                                    .iter()
                                                    .map(|(field, _)| field.clone())
                                                    .collect();
                                                format!(
                                                    "when {}({}) {{ print({}); }}",
                                                    case.name,
                                                    bindings.join(", "),
                                                    bindings[0]
                                                )
                                            }
                                        })
                                        .collect::<Vec<String>>()
                                        .join(" ")
                                })
                                .unwrap_or_default();
                            format!(
                                "; `{name}` is an enum, and a case's field is read by matching on the case: `match (x) {{ {arms} }}`"
                            )
                        }
                        _ => String::new(),
                    };
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3045",
                        format!("`{owner}` has no fields{}", hint),
                        *name_span,
                    ));
                };
                let fields = self.structs.get(type_name).cloned().unwrap_or_default();
                match fields.into_iter().find(|(field, _)| field == name) {
                    Some((_, field_type)) => Ok(field_type),
                    None => Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3046",
                        format!("`{owner}` has no field `{name}`"),
                        *name_span,
                    )),
                }
            }
            Expr::Unary {
                op: UnOp::Not,
                operand,
                span,
            } => {
                self.check_expr(operand, Some(&Type::Bool))?;
                self.require(Type::Bool, None, *span)
            }
            Expr::Binary { op, lhs, rhs, span } => self.infer_binary(*op, lhs, rhs, *span),
            // Everything else takes its type from the expectation, and is handled
            // by `check_expr`; reaching here means the expectation was missing.
            Expr::None(span) => Err(cannot_infer("`none`", *span)),
            other => {
                let span = other.span();
                Err(cannot_infer("this value", span))
            }
        }
    }

    fn infer_binary(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        match op {
            BinOp::And | BinOp::Or => {
                self.check_expr(lhs, Some(&Type::Bool))?;
                self.check_expr(rhs, Some(&Type::Bool))?;
                Ok(Type::Bool)
            }
            BinOp::Eq | BinOp::NotEq => {
                let left = self.check_expr(lhs, None)?;
                self.require_equality(&left, span)?;
                self.check_expr(rhs, Some(&left))?;
                Ok(Type::Bool)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // Text has no ordering in part 07: it has equality and nothing more.
                if self.number_beside_a_literal(lhs, rhs)?.is_some() {
                    return Ok(Type::Bool);
                }
                let left = self.check_expr(lhs, None)?;
                // An operand whose check failed makes the whole expression `Error` and the
                // operator is not reported: the mistake is already on the page, and an
                // operator applied to `<error>` says nothing a reader does not know.
                if left == Type::Error {
                    self.check_expr(rhs, None)?;
                    return Ok(Type::Error);
                }
                if !left.is_numeric() {
                    let right = self.check_expr(rhs, None)?;
                    return Err(binary_error(op, &left, &right, span));
                }
                self.check_expr(rhs, Some(&left))?;
                Ok(Type::Bool)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                if let Some(found) = self.number_beside_a_literal(lhs, rhs)? {
                    self.record(span, found.clone());
                    return Ok(found);
                }
                let left = self.check_expr(lhs, None)?;
                if left == Type::Error {
                    self.check_expr(rhs, None)?;
                    return Ok(Type::Error);
                }
                if op == BinOp::Add && left == Type::String {
                    self.check_expr(rhs, Some(&Type::String))?;
                    self.record(span, Type::String);
                    return Ok(Type::String);
                }
                if !left.is_numeric() {
                    let right = self.check_expr(rhs, None)?;
                    return Err(binary_error(op, &left, &right, span));
                }
                if op == BinOp::Rem && left.is_float() {
                    return Err(binary_error(op, &left, &left, span));
                }
                self.check_expr(rhs, Some(&left))?;
                self.record(span, left.clone());
                Ok(left)
            }
        }
    }

    /// A number on one side and an untyped literal on the other: the literal takes
    /// the number's type, whichever side it is written on.
    fn number_beside_a_literal(
        &mut self,
        lhs: &Expr,
        rhs: &Expr,
    ) -> Result<Option<Type>, Diagnostic> {
        let (literal, other) = match (untyped_number(lhs), untyped_number(rhs)) {
            (true, false) => (lhs, rhs),
            (false, true) => (rhs, lhs),
            _ => return Ok(None),
        };
        let found = self.check_expr(other, None)?;
        if !found.is_numeric() {
            return Ok(None);
        }
        self.check_expr(literal, Some(&found))?;
        Ok(Some(found))
    }

    /// The type of a call through an expression that is not a name: a field that
    /// holds a function, a position that holds one, or a parenthesised expression.
    fn check_value_call(
        &mut self,
        callee: &Expr,
        args: &[crate::ast::Arg],
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        // `value.method(...)`: a method the value's type declares. A field the
        // struct has is read first, so a field that holds a function keeps working.
        if let Expr::Field {
            value: base,
            name,
            name_span,
            ..
        } = callee
        {
            let base_type = self.check_expr(base, None)?;
            let has_field = match &base_type {
                Type::Struct(struct_name) => self
                    .structs
                    .get(struct_name)
                    .is_some_and(|fields| fields.iter().any(|(field, _)| field == name)),
                _ => false,
            };
            if !has_field {
                // A type parameter constrained by `where T: Show` has exactly that
                // trait's methods inside the body (YEV-TYPE-18), with `Self` standing
                // for the parameter, and the call is recorded against the parameter so
                // the dictionary the call site passes decides the method at run time.
                let builtin = if name == "items" {
                    builtin_iterable(&base_type).map(|element| {
                        (
                            Some("Iterable".to_string()),
                            Signature {
                                params: vec![base_type.clone()],
                                result: Type::List(Box::new(element)),
                                type_params: Vec::new(),
                                where_clauses: Vec::new(),
                            },
                        )
                    })
                } else {
                    None
                };
                let granted = match &base_type {
                    Type::Param(parameter) => self.where_clauses.get(parameter).cloned().and_then(
                        |(trait_name, arguments)| {
                            let signature = self
                                .traits
                                .get(&trait_name)
                                .and_then(|info| {
                                    info.methods
                                        .iter()
                                        .find(|(declared, _)| declared == name)
                                        .map(|(_, signature)| signature.clone())
                                })
                                .map(|signature| {
                                    let mut bindings = HashMap::new();
                                    bindings.insert("Self".to_string(), base_type.clone());
                                    for (position, parameter) in self
                                        .traits
                                        .get(&trait_name)
                                        .map(|info| info.params.clone())
                                        .unwrap_or_default()
                                        .iter()
                                        .enumerate()
                                    {
                                        if let Some(argument) = arguments.get(position) {
                                            bindings.insert(parameter.clone(), argument.clone());
                                        }
                                    }
                                    Signature {
                                        params: signature
                                            .params
                                            .iter()
                                            .map(|param| substitute(param, &bindings))
                                            .collect(),
                                        result: substitute(&signature.result, &bindings),
                                        type_params: Vec::new(),
                                        where_clauses: Vec::new(),
                                    }
                                });
                            signature.map(|signature| (Some(trait_name), signature))
                        },
                    ),
                    _ => None,
                };
                if let Some((owner, public)) =
                    self.method_owner.get(&(base_type.internal(), name.clone()))
                {
                    if !public && *owner != self.current_module {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3126",
                            format!(
                                "`{name}` is a method of an extension declared in `{owner}`, and that extension does not say `pub`"
                            ),
                            *name_span,
                        ));
                    }
                }
                let inherent = self
                    .methods
                    .get(&base_type.internal())
                    .and_then(|methods| methods.get(name))
                    .cloned();
                let from_trait = self
                    .trait_methods
                    .get(&base_type.internal())
                    .and_then(|methods| methods.get(name))
                    .cloned();
                let resolved = match (inherent, from_trait) {
                    _ if builtin.is_some() => builtin,
                    _ if granted.is_some() => granted,
                    (Some(signature), _) => Some((None, signature)),
                    (None, Some(list)) if list.len() == 1 => {
                        let (trait_name, signature) = list.into_iter().next().expect("one entry");
                        Some((Some(trait_name), signature))
                    }
                    (None, Some(list)) => {
                        let mut traits: Vec<String> =
                            list.into_iter().map(|(trait_name, _)| trait_name).collect();
                        traits.sort();
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3069",
                            format!(
                                "`{name}` on `{base_type}` comes from {}, and the call has no one answer",
                                traits.join(" and ")
                            ),
                            span,
                        ));
                    }
                    (None, None) => None,
                };
                let Some((trait_name, signature)) = resolved else {
                    // A name that is a builtin function is one a reader has probably reached for
                    // as a method: `xs.len()` is the obvious spelling of `len(xs)`, and a refusal
                    // that only says the method does not exist leaves them to guess. The suggestion
                    // names the spelling that works, and says that a method call is not lowered to
                    // machine code yet, so nobody concludes the interpreter's answer is the
                    // compiler's.
                    let suggestion = if crate::checker::builtin_function_names()
                        .contains(&name.as_str())
                    {
                        format!(
                            "`{base_type}` has no method `{name}`: write `{name}(x)` - a method call is not lowered to machine code yet"
                        )
                    } else {
                        format!("`{base_type}` has no method `{name}`")
                    };
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3064",
                        suggestion,
                        *name_span,
                    ));
                };
                let rest: Vec<Type> = signature.params.iter().skip(1).cloned().collect();
                if rest.len() != args.len() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3059",
                        format!(
                            "this call takes {} but {} {} given",
                            rest.len(),
                            args.len(),
                            if args.len() == 1 { "was" } else { "were" }
                        ),
                        span,
                    ));
                }
                for (argument, wanted) in args.iter().zip(rest.iter()) {
                    self.check_expr(&argument.value, Some(wanted))?;
                }
                // The key the interpreter registers a method under is built from the name
                // the compiler keys on, not from the one a message says (part 05 §5.6): the
                // two were the same string until a message stopped printing `::`.
                self.method_calls.insert(
                    span.start,
                    match trait_name {
                        Some(trait_name) => {
                            format!("{}.{trait_name}.{name}", base_type.internal())
                        }
                        None => format!("{}.{name}", base_type.internal()),
                    },
                );
                return self.require(signature.result.clone(), expected, span);
            }
        }
        let found = self.check_expr(callee, None)?;
        let Type::Function(inputs, output, _) = found else {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3058",
                format!("this call is on `{found}`, and only a function can be called"),
                span,
            ));
        };
        if inputs.len() != args.len() {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3059",
                format!(
                    "this call takes {} but {} {} given",
                    inputs.len(),
                    args.len(),
                    if args.len() == 1 { "was" } else { "were" }
                ),
                span,
            ));
        }
        for (argument, input) in args.iter().zip(inputs.iter()) {
            self.check_expr(&argument.value, Some(input))?;
        }
        self.require((*output).clone(), expected, span)
    }

    fn check_call(
        &mut self,
        callee: &str,
        args: &[crate::ast::Arg],
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        // A declaration of another module carries its module in front of its name, and no
        // program writes that: every message here says what the reader wrote (part 05 §5.6).
        let written = crate::link::written_name(callee);
        match callee {
            PRINT => {
                for argument in args {
                    let found = self.check_expr(&argument.value, None)?;
                    if !printable(&found) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3023",
                            format!(
                                "`print` cannot write a value of type `{found}`: a program prints a number, a `Bool`, a `String` or a `List<Int64>`"
                            ),
                            argument.value.span(),
                        ));
                    }
                }
                self.require(Type::Unit, expected, span)
            }
            SOME => {
                // `some(4)` in an `?Int8` place is an `Int8`: the expectation
                // reaches the argument, as it does for `ok` and `err`.
                let wanted = expected.and_then(|found| found.inner().cloned());
                let inner = self.check_expr(&args[0].value, wanted.as_ref())?;
                self.refuse_handle(&inner, args[0].value.span())?;
                self.refuse_group(&inner, args[0].value.span())?;
                self.require(Type::Option(Box::new(inner)), expected, span)
            }
            OK | ERR => {
                let wanted = match expected {
                    Some(found @ Type::Result(_, _)) => found.clone(),
                    _ => {
                        return Err(cannot_infer(&format!("`{written}(...)`"), span));
                    }
                };
                let Type::Result(ok, error) = wanted.clone() else {
                    unreachable!("the match above accepts only a Result")
                };
                let wanted_half = if callee == OK { ok } else { error };
                let found_half = self.check_expr(&args[0].value, Some(&wanted_half))?;
                self.refuse_handle(&found_half, args[0].value.span())?;
                self.refuse_group(&found_half, args[0].value.span())?;
                Ok(wanted)
            }
            GET => {
                let container = self.check_expr(&args[0].value, None)?;
                let Type::Map(key, value) = &container else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3055",
                        format!(
                            "`{written}` needs {}, and `{container}` is not one",
                            "a map"
                        ),
                        span,
                    ));
                };
                self.check_expr(&args[1].value, Some(key))?;
                self.require(Type::Option(value.clone()), expected, span)
            }
            HAS => {
                let container = self.check_expr(&args[0].value, None)?;
                match &container {
                    Type::Map(key, _) => {
                        self.check_expr(&args[1].value, Some(key))?;
                    }
                    Type::Set(item) => {
                        self.check_expr(&args[1].value, Some(item))?;
                    }
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3055",
                            format!(
                                "`{written}` needs {}, and `{other}` is not one",
                                "a map or a set"
                            ),
                            span,
                        ));
                    }
                }
                self.require(Type::Bool, expected, span)
            }
            KEYS | VALUES => {
                let container = self.check_expr(&args[0].value, None)?;
                let Type::Map(key, value) = &container else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3055",
                        format!(
                            "`{written}` needs {}, and `{container}` is not one",
                            "a map"
                        ),
                        span,
                    ));
                };
                let part = if callee == KEYS { key } else { value };
                self.require(Type::List(part.clone()), expected, span)
            }
            RANGE => {
                self.check_expr(&args[0].value, Some(&Type::Int(crate::types::Width::W64)))?;
                self.check_expr(&args[1].value, Some(&Type::Int(crate::types::Width::W64)))?;
                self.require(Type::Range, expected, span)
            }
            PANIC => {
                self.check_expr(&args[0].value, Some(&Type::String))?;
                self.require(Type::Unit, expected, span)
            }
            ASSERT => {
                self.check_expr(&args[0].value, Some(&Type::Bool))?;
                self.check_expr(&args[1].value, Some(&Type::String))?;
                self.require(Type::Unit, expected, span)
            }
            OPEN | CREATE => {
                self.check_expr(&args[0].value, Some(&Type::String))?;
                self.require(Type::File, expected, span)
            }
            READ_TEXT => {
                self.handle_argument(&args[0].value)?;
                self.require(Type::String, expected, span)
            }
            READ_BYTES => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::String) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3136",
                        format!(
                            "`read_bytes` reads the file a `String` names, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(
                    Type::Option(Box::new(Type::List(Box::new(Type::Int(
                        crate::types::Width::W64,
                    ))))),
                    expected,
                    span,
                )
            }
            TEXT_LENGTH => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::String) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3128",
                        format!(
                            "`text_length` counts the bytes of a `String`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::Int(crate::types::Width::W64), expected, span)
            }
            INT_TEXT => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::Int(crate::types::Width::W64)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3168",
                        format!(
                            "`int_text` writes the digits of an `Int64`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::String, expected, span)
            }
            FLOAT_TEXT => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::Float(crate::types::Width::W64)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3169",
                        format!(
                            "`float_text` writes the digits of a `Float64`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::String, expected, span)
            }
            FLOAT_PARSE => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::String) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3170",
                        format!(
                            "`float_parse` reads a number from a `String`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(
                    Type::Option(Box::new(Type::Float(crate::types::Width::W64))),
                    expected,
                    span,
                )
            }
            TEXT_SLICE => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::String) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3129",
                        format!(
                            "`text_slice` takes a `String` and two whole numbers, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                let index = Type::Int(crate::types::Width::W64);
                self.check_expr(&args[1].value, Some(&index))?;
                self.check_expr(&args[2].value, Some(&index))?;
                self.require(Type::String, expected, span)
            }
            SPAWN => {
                let found = self.check_expr(&args[0].value, None)?;
                let Type::Function(inputs, output, _) = &found else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3131",
                        format!(
                            "`spawn` takes a function that takes nothing, and `{found}` is not one"
                        ),
                        span,
                    ));
                };
                if !inputs.is_empty() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3131",
                        format!(
                            "`spawn` takes a function that takes nothing, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::Task(output.clone()), expected, span)
            }
            JOIN => {
                let found = self.check_expr(&args[0].value, None)?;
                let Type::Task(result) = &found else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3132",
                        format!("`join` waits for a `Task`, and `{found}` is not one"),
                        span,
                    ));
                };
                self.require((**result).clone(), expected, span)
            }
            CANCEL => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::Task(_)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3134",
                        format!("`cancel` asks a `Task` to stop, and `{found}` is not one"),
                        span,
                    ));
                }
                self.require(Type::Unit, expected, span)
            }
            CHANNEL => {
                // A channel carries one type, and the place it is written says which: a
                // `Channel<T>` that is not written anywhere is a channel nobody can receive
                // from (part 13 §13.5.7).
                self.check_expr(&args[0].value, Some(&Type::Int(crate::types::Width::W64)))?;
                let Some(Type::Channel(item)) = expected else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3142",
                        "`channel` makes a `Channel<T>`, and the type of the values it carries is written where it is made: `let queue: Channel<Int64> = channel(2);`".to_string(),
                        span,
                    ));
                };
                Ok(Type::Channel(item.clone()))
            }
            SEND => {
                let queue = self.check_expr(&args[0].value, None)?;
                let Type::Channel(item) = &queue else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3143",
                        format!("`{callee}` works on a `Channel<T>`, and `{queue}` is not one"),
                        args[0].value.span(),
                    ));
                };
                self.check_expr(&args[1].value, Some(item))?;
                self.require(Type::Unit, expected, span)
            }
            RECEIVE => {
                let queue = self.check_expr(&args[0].value, None)?;
                let Type::Channel(item) = &queue else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3143",
                        format!("`{callee}` works on a `Channel<T>`, and `{queue}` is not one"),
                        args[0].value.span(),
                    ));
                };
                self.require(Type::Option(item.clone()), expected, span)
            }
            CLOSE_CHANNEL => {
                let queue = self.check_expr(&args[0].value, None)?;
                if !matches!(queue, Type::Channel(_)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3143",
                        format!("`{callee}` works on a `Channel<T>`, and `{queue}` is not one"),
                        args[0].value.span(),
                    ));
                }
                self.require(Type::Unit, expected, span)
            }
            WITH_TIMEOUT => {
                // The duration is a whole number of milliseconds, and the operation is a
                // function that takes nothing: it runs as a task of its own, so the answer is
                // the result it would have answered, or nothing (part 13 §13.5.10).
                self.check_expr(&args[0].value, Some(&Type::Int(crate::types::Width::W64)))?;
                let operation = self.check_expr(&args[1].value, None)?;
                let Type::Function(params, result, _) = &operation else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3148",
                        format!("`{callee}` runs a function, and `{operation}` is not one"),
                        args[1].value.span(),
                    ));
                };
                if !params.is_empty() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3149",
                        format!(
                            "`{callee}` runs a function that takes nothing, and this one takes {}",
                            params.len()
                        ),
                        args[1].value.span(),
                    ));
                }
                self.require(Type::Option(result.clone()), expected, span)
            }
            STREAM => {
                // A stream is the receive-only view of a channel, so it carries the type of the
                // values the channel carries, and the place it is made says which: a
                // `Stream<T>` written nowhere is a stream nobody can read a value out of
                // (part 13 §13.5.9).
                let queue = self.check_expr(&args[0].value, None)?;
                let Type::Channel(item) = &queue else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3146",
                        format!("`stream` reads from a `Channel<T>`, and `{queue}` is not one"),
                        args[0].value.span(),
                    ));
                };
                let Some(Type::Stream(wanted)) = expected else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3144",
                        "`stream` makes a `Stream<T>`, and the type of the values it carries is written where it is made: `let inbox: Stream<Int64> = stream(queue);`".to_string(),
                        span,
                    ));
                };
                if wanted.as_ref() != item.as_ref() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3147",
                        format!("`stream` reads `{item}` from its channel, and this one is written `Stream<{wanted}>`: a stream carries the type its channel carries"),
                        span,
                    ));
                }
                Ok(Type::Stream(item.clone()))
            }
            NEXT => {
                let stream = self.check_expr(&args[0].value, None)?;
                let Type::Stream(item) = &stream else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3145",
                        format!("`{callee}` works on a `Stream<T>`, and `{stream}` is not one"),
                        args[0].value.span(),
                    ));
                };
                self.require(Type::Option(item.clone()), expected, span)
            }
            SLEEP => {
                // A duration is a whole number of milliseconds, and waiting for it is a wait
                // like any other (part 13 §13.5.6).
                self.check_expr(&args[0].value, Some(&Type::Int(crate::types::Width::W64)))?;
                self.require(Type::Unit, expected, span)
            }
            AWAIT => {
                // A body that waits may suspend, which is what its type says when it is an
                // anonymous function (part 13 §13.5.1).
                self.body_suspends = true;
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::Task(_)) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3135",
                        format!("`await` waits for a `Task`, and `{found}` is not one"),
                        span,
                    ));
                }
                // `await` is a statement of a task body, so the value it would answer has
                // nowhere to go: a task's result is read with `join` (part 13 §13.4.3).
                self.require(Type::Unit, expected, span)
            }
            GROUP => self.require(Type::TaskGroup, expected, span),
            SPAWN_IN => {
                let found = self.check_expr(&args[0].value, None)?;
                if found != Type::TaskGroup {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3138",
                        format!(
                            "`{}` takes a `TaskGroup`, and `{found}` is not one",
                            SPAWN_IN
                        ),
                        args[0].value.span(),
                    ));
                }
                let body = self.check_expr(&args[1].value, None)?;
                let Type::Function(inputs, output, _) = &body else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3139",
                        format!(
                            "`spawn_in` takes a function that takes nothing, and `{body}` is not one"
                        ),
                        args[1].value.span(),
                    ));
                };
                if !inputs.is_empty() {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3139",
                        format!(
                            "`spawn_in` takes a function that takes nothing, and `{body}` is not one"
                        ),
                        args[1].value.span(),
                    ));
                }
                self.require(Type::Task(output.clone()), expected, span)
            }
            JOIN_GROUP => {
                let found = self.check_expr(&args[0].value, None)?;
                if found != Type::TaskGroup {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3138",
                        format!(
                            "`{}` takes a `TaskGroup`, and `{found}` is not one",
                            JOIN_GROUP
                        ),
                        args[0].value.span(),
                    ));
                }
                self.require(Type::Unit, expected, span)
            }
            CANCEL_GROUP => {
                let found = self.check_expr(&args[0].value, None)?;
                if found != Type::TaskGroup {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3138",
                        format!(
                            "`{}` takes a `TaskGroup`, and `{found}` is not one",
                            CANCEL_GROUP
                        ),
                        args[0].value.span(),
                    ));
                }
                self.require(Type::Unit, expected, span)
            }
            GROUP_LIVE => {
                let found = self.check_expr(&args[0].value, None)?;
                if found != Type::TaskGroup {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3138",
                        format!(
                            "`{}` takes a `TaskGroup`, and `{found}` is not one",
                            GROUP_LIVE
                        ),
                        args[0].value.span(),
                    ));
                }
                self.require(Type::Int(crate::types::Width::W64), expected, span)
            }
            TEXT_BYTE => {
                let found = self.check_expr(&args[0].value, None)?;
                if !matches!(found, Type::String) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3130",
                        format!(
                            "`text_byte` reads one byte of a `String`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                let index = Type::Int(crate::types::Width::W64);
                self.check_expr(&args[1].value, Some(&index))?;
                self.require(Type::Int(crate::types::Width::W64), expected, span)
            }
            WRITE_TEXT => {
                self.handle_argument(&args[0].value)?;
                self.check_expr(&args[1].value, Some(&Type::String))?;
                self.require(Type::Unit, expected, span)
            }
            WRITE_BYTES => {
                self.handle_argument(&args[0].value)?;
                let found = self.check_expr(&args[1].value, None)?;
                let bytes = Type::List(Box::new(Type::Int(crate::types::Width::W64)));
                if found != bytes {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3173",
                        format!(
                            "`write_bytes` writes a `List<Int64>` of bytes, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::Unit, expected, span)
            }
            PUSH => {
                // `push` answers a new list and changes neither: a list is a value.
                let container = self.check_expr(&args[0].value, None)?;
                let element = match &container {
                    Type::List(element) => (**element).clone(),
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3088",
                            format!(
                                "`{written}` adds an item to a `List`, and `{other}` is not one"
                            ),
                            span,
                        ));
                    }
                };
                self.check_expr(&args[1].value, Some(&element))?;
                self.require(Type::List(Box::new(element)), expected, span)
            }
            SUBSEQUENCE => {
                // A copy of a range, not a view: the result is a new `List<T>`, and the
                // bounds are checked when the program runs because they may be computed.
                let container = self.check_expr(&args[0].value, None)?;
                let element = match &container {
                    Type::List(element) => (**element).clone(),
                    Type::Array(element, _) => (**element).clone(),
                    other => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3072",
                            format!(
                                "`{written}` copies a range of a `List`, a `Vector` or an `Array`, and `{other}` is not one"
                            ),
                            span,
                        ));
                    }
                };
                let index = Type::Int(crate::types::Width::W64);
                self.check_expr(&args[1].value, Some(&index))?;
                self.check_expr(&args[2].value, Some(&index))?;
                self.require(Type::List(Box::new(element)), expected, span)
            }
            LEN => {
                let found = self.check_expr(&args[0].value, None)?;
                if found == Type::Error {
                    return Ok(Type::Error);
                }
                if !matches!(
                    found,
                    Type::List(_) | Type::Array(_, _) | Type::Map(_, _) | Type::Set(_)
                ) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3040",
                        format!(
                            "`len` counts the values in a `List`, an `Array`, a `Map` or a `Set`, and `{found}` is not one"
                        ),
                        span,
                    ));
                }
                self.require(Type::Int(crate::types::Width::W64), expected, span)
            }
            _ => {
                // A call through a variable is a call through a function value, and
                // the variable's type says what it takes and returns.
                if let Some(found) = self.lookup(callee).cloned() {
                    let Type::Function(inputs, output, _) = found else {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3056",
                            format!("`{written}` is `{found}`, and only a function can be called"),
                            span,
                        ));
                    };
                    if inputs.len() != args.len() {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3007",
                            format!(
                                "`{written}` takes {} but {} {} given",
                                inputs.len(),
                                args.len(),
                                if args.len() == 1 { "was" } else { "were" }
                            ),
                            span,
                        ));
                    }
                    for (argument, input) in args.iter().zip(inputs.iter()) {
                        self.check_expr(&argument.value, Some(input))?;
                    }
                    return self.require((*output).clone(), expected, span);
                }
                if let Some(found) = self.construct(callee, args, span, expected)? {
                    // A construction is a value like any other: the place it is
                    // written has to want its type. Without this the program states
                    // one type and holds another.
                    return self.require(found, expected, span);
                }
                // An overload set is chosen by how many arguments the call passes, and
                // a set the call cannot choose one from is ambiguous (part 08 §8.4).
                let candidates: Vec<Signature> = self
                    .functions
                    .get(callee)
                    .map(|set| {
                        set.iter()
                            .filter(|signature| signature.params.len() == args.len())
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                let signature = match candidates.len() {
                    1 => candidates.into_iter().next().expect("one candidate"),
                    0 => {
                        let Some(set) = self.functions.get(callee) else {
                            // The resolver reports an unknown function; a program that
                            // reaches here has one.
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3009",
                                format!("unknown function `{written}`"),
                                span,
                            ));
                        };
                        let wanted = set
                            .first()
                            .map(|signature| signature.params.len())
                            .unwrap_or_default();
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3059",
                            format!(
                                "this call takes {wanted} but {} {} given",
                                args.len(),
                                if args.len() == 1 { "was" } else { "were" }
                            ),
                            span,
                        ));
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3090",
                            format!(
                                "`{}` is declared more than once taking {} argument{}, and the set has no one answer",
                                crate::link::written_name(callee),
                                args.len(),
                                if args.len() == 1 { "" } else { "s" }
                            ),
                            span,
                        ));
                    }
                };
                if signature.type_params.is_empty() {
                    for (argument, param) in args.iter().zip(signature.params.iter()) {
                        self.check_expr(&argument.value, Some(param))?;
                    }
                    return self.require(signature.result, expected, span);
                }
                // A generic call infers its type arguments from its arguments
                // (YEV-TYPE-17), and a parameter that two arguments disagree about is
                // refused rather than settled by order.
                let mut bindings: HashMap<String, Type> = HashMap::new();
                for (argument, param) in args.iter().zip(signature.params.iter()) {
                    let found = self.check_expr(&argument.value, None)?;
                    if !unify(param, &found, &mut bindings) {
                        // A parameter two arguments disagree about is named, with the
                        // function it belongs to (YEV-TYPE-22).
                        if let Type::Param(name) = param {
                            if let Some(bound) = bindings.get(name) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3074",
                                    format!(
                                        "`{name}` in `{written}` is `{bound}` in one argument and `{found}` in another"
                                    ),
                                    argument.value.span(),
                                ));
                            }
                        }
                        return Err(mismatch(
                            &substitute(param, &bindings),
                            &found,
                            argument.value.span(),
                        ));
                    }
                }
                for name in &signature.type_params {
                    if !bindings.contains_key(name) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3075",
                            format!(
                                "`{name}` in `{written}` is settled by no argument, so the call cannot name the type it wants"
                            ),
                            span,
                        ));
                    }
                }
                // A `where` clause is discharged here, where the type is known: the
                // type the call bound the parameter to must implement the trait, and
                // the dictionary this call passes records that binding (YEV-TYPE-18).
                let mut dictionary: Vec<(String, String)> = Vec::new();
                for (parameter, trait_name, arguments) in &signature.where_clauses {
                    // The trait's arguments are what the clause asks the type to
                    // implement, with the call's bindings applied to them.
                    let wanted: Vec<Type> = arguments
                        .iter()
                        .map(|argument| substitute(argument, &bindings))
                        .collect();
                    // An implementation that is absent is not an implementation with no
                    // arguments: the two are told apart before the arguments are read.
                    // The trait is named with its arguments, because `Iterable<Int64>`
                    // and `Iterable<String>` are two requirements (part 10 §10.3).
                    let named = if wanted.is_empty() {
                        crate::link::written_name(trait_name).to_string()
                    } else {
                        format!(
                            "{}<{}>",
                            crate::link::written_name(trait_name),
                            wanted
                                .iter()
                                .map(|argument| argument.to_string())
                                .collect::<Vec<String>>()
                                .join(", ")
                        )
                    };
                    let satisfied = |implemented: Option<&Vec<String>>| {
                        implemented.is_some_and(|written_arguments| {
                            written_arguments.len() == wanted.len()
                                && written_arguments
                                    .iter()
                                    .zip(wanted.iter())
                                    .all(|(written, wanted)| written == &wanted.to_string())
                        })
                    };
                    match bindings.get(parameter).cloned() {
                        Some(Type::Param(inner)) => {
                            // Inside a generic body the clause already in scope is what
                            // discharges the callee's, so the dictionary passes the
                            // parameter through and the call site further out fills it.
                            match self.where_clauses.get(&inner) {
                                Some((granted, granted_arguments))
                                    if granted == trait_name && granted_arguments == &wanted =>
                                {
                                    dictionary.push((parameter.clone(), inner.clone()));
                                }
                                _ => {
                                    return Err(Diagnostic::new(
                                        Phase::Resolve,
                                        "YEV3080",
                                        format!(
                                            "`{inner}` does not satisfy `{named}`, and `{written}` needs it for `{parameter}`"
                                        ),
                                        span,
                                    ));
                                }
                            }
                        }
                        Some(found) => {
                            let builtin_satisfies = trait_name == "Iterable"
                                && wanted.len() == 1
                                && builtin_iterable(&found).is_some_and(|element| {
                                    element.internal() == wanted[0].internal()
                                });
                            if builtin_satisfies {
                                dictionary.push((parameter.clone(), found.internal()));
                                continue;
                            }
                            let implements = self
                                .implemented
                                .get(&(found.internal(), trait_name.clone()));
                            if !satisfied(implements) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3080",
                                    format!(
                                        "`{found}` does not satisfy `{named}`, and `{written}` needs it for `{parameter}`"
                                    ),
                                    span,
                                ));
                            }
                            dictionary.push((parameter.clone(), found.internal()));
                        }
                        None => {}
                    }
                }
                if !dictionary.is_empty() {
                    self.dictionaries.insert(span.start, dictionary);
                }
                self.require(substitute(&signature.result, &bindings), expected, span)
            }
        }
    }

    // ------------------------------------------------------------- literals

    /// The type of an integer literal, with the context's expectation applied.
    fn integer_literal(
        &mut self,
        magnitude: u128,
        negated: bool,
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let found = match expected {
            Some(wanted) if wanted.is_integer() => wanted.clone(),
            // A whole number the context does not type takes `Int64`, and it has
            // to fit that type: a larger value states its type with a suffix.
            _ => Type::default_integer(),
        };
        if found.is_integer() && !found.integer_fits(magnitude, negated) {
            let bounds = found.integer_bounds().expect("an integer type has bounds");
            let value = match signed_value(magnitude, negated) {
                Some(value) => value.to_string(),
                None => format!("{magnitude}"),
            };
            let range = format!("{} to {}", bounds.min, bounds.max);
            return Err(does_not_fit(&value, &found, &range, span));
        }
        self.require(found, expected, span)
    }

    /// The type of a number with a fractional part.
    fn float_literal(
        &mut self,
        value: f64,
        negated: bool,
        span: Span,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let value = if negated { -value } else { value };
        let found = match expected {
            Some(wanted) if wanted.is_float() => {
                let bound = wanted.float_bound().expect("a float type has a bound");
                if value.abs() > bound {
                    let range = format!("-{bound:e} to {bound:e}");
                    return Err(does_not_fit(&value.to_string(), wanted, &range, span));
                }
                wanted.clone()
            }
            _ => Type::default_float(),
        };
        self.require(found, expected, span)
    }

    // ---------------------------------------------------------------- plumbing

    /// Record what an arithmetic expression's type is, for the interpreter.
    fn record(&mut self, span: Span, found: Type) {
        self.arithmetic.insert((span.start, span.end), found);
    }

    /// Refuse a `File` stored as the payload of an `Option` or a `Result`: a handle is not
    /// stored in a container, and an `Option` is one (part 11 §11.5). Without this, a
    /// `?File` is a value a task could be handed.
    fn refuse_handle(&self, found: &Type, span: Span) -> Result<(), Diagnostic> {
        if *found == Type::File {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3096",
                "a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                span,
            ));
        }
        Ok(())
    }

    /// Refuse a `TaskGroup` where it would be stored: a group is a handle to a set of
    /// tasks, and a copy in a container would be a second owner of the same members
    /// (part 13 §13.4.7).
    fn refuse_group(&self, found: &Type, span: Span) -> Result<(), Diagnostic> {
        if *found == Type::TaskGroup {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3137",
                "a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared".to_string(),
                span,
            ));
        }
        Ok(())
    }

    /// Require a type the context expects, and report the difference when they
    /// disagree.
    fn require(
        &mut self,
        found: Type,
        expected: Option<&Type>,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if found == Type::File && expected.is_some_and(|wanted| *wanted != Type::File) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3096",
                "a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function".to_string(),
                span,
            ));
        }
        if found == Type::TaskGroup && expected.is_some_and(|wanted| *wanted != Type::TaskGroup) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3137",
                "a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared".to_string(),
                span,
            ));
        }
        // An expression whose check failed is `Error`, and `Error` is accepted wherever a
        // type is expected: the mistake was reported where it happened, and repeating it at
        // every use would turn one mistake into a page of them. The exception is a type the
        // user wrote, which the `let` arm of `check_stmt` covers.
        if found == Type::Error {
            return Ok(found);
        }
        match expected {
            Some(wanted) if *wanted != found => Err(mismatch(wanted, &found, span)),
            _ => Ok(found),
        }
    }

    /// Check one statement, keeping what went wrong and carrying on with the next. The
    /// statements after a mistake are still checked, so two independent mistakes report two.
    fn step(&mut self, statement: &Stmt) {
        if let Err(diagnostic) = self.check_stmt(statement) {
            self.errors.push(diagnostic);
        }
    }

    /// The first argument of `read_text` and `write_text`: a handle, or a borrow of one,
    /// because neither of them takes the ownership (part 11 §11.5).
    fn handle_argument(&mut self, argument: &Expr) -> Result<(), Diagnostic> {
        let found = self.check_expr(argument, None)?;
        match found {
            Type::File | Type::Ref(_, _) => Ok(()),
            other => Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3104",
                format!("expected a `File`, found `{other}`"),
                argument.span(),
            )),
        }
    }

    fn lookup(&self, name: &str) -> Option<&Type> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// The scope a name is bound in, innermost first: the binding a use of the name
    /// reaches.
    fn binding_scope(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
    }

    /// The name a handle was moved into, when the binding a use reaches has been moved.
    fn moved_owner(&self, name: &str) -> Option<String> {
        let scope = self.binding_scope(name)?;
        self.file_state
            .get(&(scope, name.to_string()))
            .and_then(|state| state.moved_to.clone())
    }

    /// Record that `source` moved its handle into `target`, refusing a move into a loop
    /// body from outside it: that body ends with every turn, so the handle would be
    /// released while a name outside still held it (part 11 §11.5).
    fn record_move(&mut self, source: &str, target: &str, span: Span) -> Result<(), Diagnostic> {
        let source_scope = self.binding_scope(source).unwrap_or(0);
        let state = self
            .file_state
            .get(&(source_scope, source.to_string()))
            .cloned()
            .unwrap_or(FileState {
                loop_depth: 0,
                moved_to: None,
            });
        if self.loop_depth > state.loop_depth {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3100",
                format!(
                    "`{source}` is declared outside the loop, and a move into the loop's body would release the handle when the turn ends: move it before the loop, or open it inside the body"
                ),
                span,
            ));
        }
        let here = self.scopes.len().saturating_sub(1);
        self.file_state
            .entry((source_scope, source.to_string()))
            .or_insert(state)
            .moved_to = Some(target.to_string());
        let _ = here;
        Ok(())
    }

    /// The type a literal suffix names.
    fn type_of_suffix(&self, name: &str) -> Option<Type> {
        crate::types::numeric_from_name(name)
    }

    /// Turn a written type into the type it names.
    /// Resolve a type written on a `let` or a `var`: the one place a resource type may
    /// be written (part 11 §11.5).
    fn resolve_binding_type(&self, syntax: &TypeSyntax) -> Result<Type, Diagnostic> {
        self.resolve_type_with(syntax, Place::Binding)
    }

    /// Resolve the type of a parameter: the one place a borrow of a resource is written.
    fn resolve_parameter_type(&self, syntax: &TypeSyntax) -> Result<Type, Diagnostic> {
        self.resolve_type_with(syntax, Place::Parameter)
    }

    fn resolve_type(&self, syntax: &TypeSyntax) -> Result<Type, Diagnostic> {
        self.resolve_type_with(syntax, Place::Elsewhere)
    }

    fn resolve_type_with(&self, syntax: &TypeSyntax, place: Place) -> Result<Type, Diagnostic> {
        // `&T` and `&mut T`: a borrow lives for the call it is passed to, so it is
        // written on a parameter and nowhere else (part 11 §11.5).
        if let Some(mutable) = syntax.borrow {
            if place != Place::Parameter {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3102",
                    "a borrow lives for the call it is passed to, so `&File` is written on a parameter and nowhere else: not on a binding, a return type, a field or an element of another type".to_string(),
                    syntax.name_span,
                ));
            }
            let lent = self.resolve_type_with(
                &TypeSyntax {
                    borrow: None,
                    ..syntax.clone()
                },
                Place::Binding,
            )?;
            if lent != Type::File {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3101",
                    format!(
                        "`{lent}` is not something a borrow lends: every other value is a copy, and borrowing a copy changes nothing, so `&` is written before a resource"
                    ),
                    syntax.name_span,
                ));
            }
            return Ok(Type::Ref(Box::new(Type::File), mutable));
        }
        // A function type has no name of its own: `(A, B) -> R` is written with its
        // inputs on the left and its output after the arrow.
        if let Some(output) = &syntax.output {
            let mut inputs = Vec::with_capacity(syntax.args.len());
            for argument in &syntax.args {
                inputs.push(self.resolve_type(argument)?);
            }
            let result = self.resolve_type(output)?;
            let function = Type::Function(inputs, Box::new(result), false);
            return Ok(if syntax.optional {
                Type::Option(Box::new(function))
            } else {
                function
            });
        }
        if let Some(elements) = &syntax.tuple {
            let mut resolved = Vec::with_capacity(elements.len());
            for element in elements {
                resolved.push(self.resolve_type(element)?);
            }
            let tuple = Type::Tuple(resolved);
            return Ok(if syntax.optional {
                Type::Option(Box::new(tuple))
            } else {
                tuple
            });
        }
        let base = match syntax.name.as_str() {
            "Bool" => Type::Bool,
            "String" => Type::String,
            "Unit" => Type::Unit,
            "Option" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Option", 1, syntax));
                }
                Type::Option(Box::new(self.resolve_type(&syntax.args[0])?))
            }
            "Result" => {
                if syntax.args.len() != 2 {
                    return Err(type_arguments("Result", 2, syntax));
                }
                let ok = self.resolve_type(&syntax.args[0])?;
                let error = self.resolve_type(&syntax.args[1])?;
                Type::Result(Box::new(ok), Box::new(error))
            }
            // `Vector<T>` and `List<T>` are one type with two spellings, the way
            // `?T` and `Option<T>` are (part 07 §7.2).
            "List" | "Vector" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments(syntax.name.as_str(), 1, syntax));
                }
                Type::List(Box::new(self.resolve_type(&syntax.args[0])?))
            }
            "Array" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Array", 1, syntax));
                }
                let Some(length) = syntax.length else {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3052",
                        "`Array` needs a length: write `Array<T, N>` with a whole number of values"
                            .to_string(),
                        syntax.name_span,
                    ));
                };
                Type::Array(Box::new(self.resolve_type(&syntax.args[0])?), length)
            }
            "Map" => {
                if syntax.args.len() != 2 {
                    return Err(type_arguments("Map", 2, syntax));
                }
                let key = self.resolve_type(&syntax.args[0])?;
                self.require_key(&key, syntax.args[0].span)?;
                let value = self.resolve_type(&syntax.args[1])?;
                Type::Map(Box::new(key), Box::new(value))
            }
            "Set" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Set", 1, syntax));
                }
                let item = self.resolve_type(&syntax.args[0])?;
                self.require_key(&item, syntax.args[0].span)?;
                Type::Set(Box::new(item))
            }
            "Range" => Type::Range,
            "Task" => {
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Task", 1, syntax));
                }
                // A task's result crosses out of the task, and a `File` cannot: the scope
                // that opened it ends before the program reads the result (part 11 §11.5,
                // part 13 §13.4.4).
                Type::Task(Box::new(
                    self.resolve_type_with(&syntax.args[0], Place::Elsewhere)?,
                ))
            }
            "File" => {
                // A resource stays in the scope that opened it, so its type is written
                // on a binding and nowhere else: not on a parameter, a return type, a
                // field, an element type or a type argument (part 11 §11.5).
                if place != Place::Binding {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3095",
                        "a `File` is a resource, and a resource stays in the scope that opened it: `File` is written on a `let` or a `var`, not on a parameter, a return type, a field or an element of another type".to_string(),
                        syntax.name_span,
                    ));
                }
                Type::File
            }
            "Stream" => {
                // `Stream<T>` is the receive-only view of a channel, written wherever a value is
                // bound, exactly as `Channel<T>` is (part 13 §13.5.9).
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Stream", 1, syntax));
                }
                let item = self.resolve_type(&syntax.args[0])?;
                Type::Stream(Box::new(item))
            }
            "Channel" => {
                // `Channel<T>` is a handle two tasks share, so it is written wherever a value
                // can be held and passed, like a `Task` (part 13 §13.5.7).
                if syntax.args.len() != 1 {
                    return Err(type_arguments("Channel", 1, syntax));
                }
                let item = self.resolve_type(&syntax.args[0])?;
                Type::Channel(Box::new(item))
            }
            "TaskGroup" => {
                // A group is a handle to a set of tasks, so its type is written on a
                // binding and nowhere else: not on a parameter, a return type, a field,
                // an element type or a type argument (part 13 §13.4.7).
                if place != Place::Binding {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3137",
                        "a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared".to_string(),
                        syntax.name_span,
                    ));
                }
                Type::TaskGroup
            }
            "Decimal" => {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3026",
                    "`Decimal` is part 07's exact decimal type, and this compiler does not implement it: its arithmetic arrives with the back end".to_string(),
                    syntax.name_span,
                ));
            }
            other => match crate::types::numeric_from_name(other) {
                Some(found) => found,
                None => {
                    if other == "Self" {
                        match &self.self_type {
                            Some(found) => found.clone(),
                            None => {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3017",
                                    format!("`{other}` is not a type"),
                                    syntax.name_span,
                                ));
                            }
                        }
                    } else if self.type_params.iter().any(|name| name == other) {
                        Type::Param(other.to_string())
                    } else if let Some(declaration) = self.enums.get(other) {
                        let _ = declaration;
                        Type::Enum(other.to_string())
                    } else if self.structs.contains_key(other) {
                        Type::Struct(other.to_string())
                    } else {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3017",
                            format!("`{other}` is not a type"),
                            syntax.name_span,
                        ));
                    }
                }
            },
        };
        if !syntax.args.is_empty()
            && !matches!(
                syntax.name.as_str(),
                "Option"
                    | "Result"
                    | "List"
                    | "Vector"
                    | "Array"
                    | "Map"
                    | "Set"
                    | "Task"
                    | "Channel"
                    | "Stream"
            )
        {
            return Err(type_arguments(&syntax.name, 0, syntax));
        }
        if syntax.optional {
            return Ok(Type::Option(Box::new(base)));
        }
        Ok(base)
    }
}

/// The narrowed bindings an `if` condition proves in each of its branches.
#[derive(Default)]
struct Narrowings {
    then_branch: HashMap<String, Type>,
    else_branch: HashMap<String, Type>,
}

/// Whether a statement list always leaves through a `return`.
/// Whether a statement is a call that ends the run: `panic` and `assert` stop the
/// program, so a function that ends in one does not reach its end (part 12 §12.8).
fn ends_the_run(statement: &Stmt) -> bool {
    let expression = match statement {
        Stmt::Expr(expression) => expression,
        Stmt::Return {
            value: Some(expression),
            ..
        } => expression,
        _ => return false,
    };
    matches!(expression, Expr::Call { callee, .. } if callee == PANIC || callee == ASSERT)
}

/// Whether a block leaves through `return`, `break`, `continue` or a call that ends the
/// run, which is what a `guard`'s `else` has to do (part 10 §10.1).
fn leaves_otherwise(statements: &[Stmt]) -> bool {
    match statements.last() {
        Some(Stmt::Return { .. } | Stmt::Break(_) | Stmt::Continue(_)) => true,
        Some(statement) if ends_the_run(statement) => true,
        Some(Stmt::Block { stmts, .. }) => leaves_otherwise(stmts),
        _ => false,
    }
}

fn always_returns(statements: &[Stmt], matches: &HashMap<usize, bool>) -> bool {
    // A statement after one that leaves the block cannot run: the ones after it are dead, and the
    // lowering puts them in a block nothing enters rather than refusing the program (part 12
    // §12.8). So a sequence leaves when any statement in it leaves, not only its last one — and a
    // function whose first statement returns does not reach its end.
    statements
        .iter()
        .any(|statement| leaves_the_block(statement, matches))
}

/// Whether a statement leaves the block it is in, so nothing after it in that block runs.
fn leaves_the_block(statement: &Stmt, matches: &HashMap<usize, bool>) -> bool {
    match statement {
        Stmt::Return { .. } => true,
        // A call that ends the run never comes back, so the function does not reach its
        // end after one (part 12 §12.8).
        statement if ends_the_run(statement) => true,
        // A bare block leaves when what it holds leaves.
        Stmt::Block { stmts, .. } => always_returns(stmts, matches),
        // A `match` leaves when its arms cover every case and every arm returns. That
        // is what the exhaustiveness check computes, so the answer is read from there
        // rather than guessed from the last arm's guard.
        Stmt::Match { span, .. } => matches.get(&span.start).copied().unwrap_or(false),
        // A `loop` cannot fall through: the only ways out are `return`, which leaves,
        // or `break`, which does not.
        Stmt::Loop { body, .. } => !contains_break(body),
        Stmt::If {
            then_branch,
            else_branch: Some(branch),
            ..
        } => {
            always_returns(then_branch, matches)
                && match branch {
                    ElseBranch::Block(statements) => always_returns(statements, matches),
                    ElseBranch::If(nested) => {
                        always_returns(std::slice::from_ref(&**nested), matches)
                    }
                }
        }
        _ => false,
    }
}

/// Whether a block contains a `break` that belongs to the loop it is the body of.
/// A `break` inside a nested loop, a `for` or a `while` belongs to that one.
fn contains_break(statements: &[Stmt]) -> bool {
    statements.iter().any(|statement| match statement {
        Stmt::Break(_) => true,
        Stmt::If {
            then_branch,
            else_branch,
            ..
        } => {
            contains_break(then_branch)
                || match else_branch {
                    Some(ElseBranch::Block(statements)) => contains_break(statements),
                    Some(ElseBranch::If(nested)) => contains_break(std::slice::from_ref(&**nested)),
                    None => false,
                }
        }
        Stmt::Match { arms, .. } => arms.iter().any(|arm| contains_break(&arm.body)),
        Stmt::Block { stmts, .. } => contains_break(stmts),
        _ => false,
    })
}

/// A position written as a whole number, so the checker can compare it with a fixed
/// array's length.
fn constant_position(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::Int(value, _) => Some(*value),
        Expr::Unary {
            op: UnOp::Neg,
            operand,
            ..
        } => match &**operand {
            Expr::Int(value, _) => Some(-*value),
            _ => None,
        },
        _ => None,
    }
}

/// Whether an expression is a number written without a type.
fn untyped_number(expr: &Expr) -> bool {
    match expr {
        Expr::Int(_, _) | Expr::Float(_, _) => true,
        Expr::Unary {
            op: UnOp::Neg,
            operand,
            ..
        } => {
            matches!(&**operand, Expr::Int(_, _) | Expr::Float(_, _))
        }
        _ => false,
    }
}

/// The magnitude of an integer literal, for a negation to apply to.
fn integer_literal_magnitude(expr: &Expr) -> Option<u128> {
    match expr {
        Expr::Int(magnitude, _) => u128::try_from(*magnitude).ok(),
        _ => None,
    }
}

/// The value of a float literal, for a negation to apply to.
fn float_literal_value(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Float(value, _) => Some(*value),
        _ => None,
    }
}

/// Whether `print` can write a value of this type.
/// Whether a type mentions a type parameter by name, at any depth.
fn mentions(found: &Type, name: &str) -> bool {
    match found {
        Type::Param(parameter) => parameter == name,
        Type::Option(inner) | Type::List(inner) | Type::Set(inner) => mentions(inner, name),
        Type::Array(element, _) => mentions(element, name),
        Type::Result(ok, error) | Type::Map(ok, error) => {
            mentions(ok, name) || mentions(error, name)
        }
        Type::Tuple(elements) => elements.iter().any(|element| mentions(element, name)),
        Type::Channel(item) => mentions(item, name),
        Type::Stream(item) => mentions(item, name),
        Type::Function(inputs, output, _) => {
            inputs.iter().any(|input| mentions(input, name)) || mentions(output, name)
        }
        _ => false,
    }
}

/// Match a declared parameter type against the type an argument has, binding each type
/// parameter to the type it stands for. Answers whether they agree: a parameter is
/// bound by its first sighting and has to agree with every later one.
fn unify(pattern: &Type, found: &Type, bindings: &mut HashMap<String, Type>) -> bool {
    match (pattern, found) {
        // A value whose check failed matches any pattern: the failure was reported already.
        (_, Type::Error) | (Type::Error, _) => true,
        (Type::Param(name), found) => match bindings.get(name) {
            Some(bound) => bound == found,
            None => {
                bindings.insert(name.clone(), found.clone());
                true
            }
        },
        (Type::Option(a), Type::Option(b))
        | (Type::List(a), Type::List(b))
        | (Type::Set(a), Type::Set(b)) => unify(a, b, bindings),
        (Type::Array(a, n), Type::Array(b, m)) => n == m && unify(a, b, bindings),
        (Type::Result(a, b), Type::Result(c, d)) | (Type::Map(a, b), Type::Map(c, d)) => {
            unify(a, c, bindings) && unify(b, d, bindings)
        }
        (Type::Tuple(a), Type::Tuple(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| unify(a, b, bindings))
        }
        (Type::Function(a, a_out, a_suspends), Type::Function(b, b_out, b_suspends)) => {
            a.len() == b.len()
                && a_suspends == b_suspends
                && a.iter().zip(b.iter()).all(|(a, b)| unify(a, b, bindings))
                && unify(a_out, b_out, bindings)
        }
        (pattern, found) => pattern == found,
    }
}

/// The same type with every bound type parameter replaced by the type it stands for.
fn substitute(found: &Type, bindings: &HashMap<String, Type>) -> Type {
    match found {
        Type::Param(name) => bindings.get(name).cloned().unwrap_or_else(|| found.clone()),
        Type::Option(inner) => Type::Option(Box::new(substitute(inner, bindings))),
        Type::List(inner) => Type::List(Box::new(substitute(inner, bindings))),
        Type::Set(inner) => Type::Set(Box::new(substitute(inner, bindings))),
        Type::Array(element, length) => {
            Type::Array(Box::new(substitute(element, bindings)), *length)
        }
        Type::Result(ok, error) => Type::Result(
            Box::new(substitute(ok, bindings)),
            Box::new(substitute(error, bindings)),
        ),
        Type::Map(key, value) => Type::Map(
            Box::new(substitute(key, bindings)),
            Box::new(substitute(value, bindings)),
        ),
        Type::Tuple(elements) => Type::Tuple(
            elements
                .iter()
                .map(|element| substitute(element, bindings))
                .collect(),
        ),
        Type::Channel(item) => Type::Channel(Box::new(substitute(item, bindings))),
        Type::Stream(item) => Type::Stream(Box::new(substitute(item, bindings))),
        Type::Function(inputs, output, suspends) => Type::Function(
            inputs
                .iter()
                .map(|input| substitute(input, bindings))
                .collect(),
            Box::new(substitute(output, bindings)),
            *suspends,
        ),
        other => other.clone(),
    }
}

/// The functions whose body may suspend: one whose body statement is a wait, or one whose
/// body statement calls a function that may suspend, worked out to a fixed point over the
/// call graph so the answer belongs to the declaration and not to a call site
/// (part 13 §13.5.1). A wait written anywhere but as a whole statement is refused where it
/// is written, so only a whole statement can make a body suspend.
/// Collect every call written in a body, and whether the body waits anywhere: a wait
/// inside a loop, a branch, a `match` arm or a deferred block is still a wait of that body,
/// and a call written there is still a call it makes (part 13 §13.5.1).
fn collect_calls(statements: &[Stmt], callees: &mut Vec<String>, waits: &mut bool) {
    for statement in statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } => {
                collect_expr_calls(value, callees, waits);
            }
            Stmt::Expr(expr) => collect_expr_calls(expr, callees, waits),
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                collect_expr_calls(cond, callees, waits);
                collect_calls(then_branch, callees, waits);
                match else_branch {
                    Some(ElseBranch::Block(statements)) => {
                        collect_calls(statements, callees, waits)
                    }
                    Some(ElseBranch::If(nested)) => {
                        collect_calls(std::slice::from_ref(&**nested), callees, waits)
                    }
                    None => {}
                }
            }
            Stmt::While { cond, body, .. } => {
                collect_expr_calls(cond, callees, waits);
                collect_calls(body, callees, waits);
            }
            Stmt::For { iterable, body, .. } => {
                collect_expr_calls(iterable, callees, waits);
                collect_calls(body, callees, waits);
            }
            Stmt::Loop { body, .. } | Stmt::Defer { body, .. } => {
                collect_calls(body, callees, waits);
            }
            Stmt::Block { stmts, .. } => collect_calls(stmts, callees, waits),
            Stmt::Return { value, .. } => {
                if let Some(expr) = value {
                    collect_expr_calls(expr, callees, waits);
                }
            }
            Stmt::Guard {
                condition,
                otherwise,
                ..
            } => {
                collect_expr_calls(condition, callees, waits);
                collect_calls(otherwise, callees, waits);
            }
            Stmt::Match { value, arms, .. } => {
                collect_expr_calls(value, callees, waits);
                for arm in arms {
                    collect_calls(&arm.body, callees, waits);
                }
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

/// Collect the calls one expression makes, and whether it waits.
fn collect_expr_calls(expr: &Expr, callees: &mut Vec<String>, waits: &mut bool) {
    match expr {
        // A macro call and a macro parameter are replaced before anything is checked, so
        // there is no call here to collect (part 14 §14.2).
        Expr::MacroParam { .. } | Expr::MacroCall { .. } => {}
        Expr::Call {
            callee, args, span, ..
        } => {
            if matches!(
                callee.as_str(),
                AWAIT | SLEEP | SEND | RECEIVE | NEXT | WITH_TIMEOUT
            ) {
                *waits = true;
            } else {
                callees.push(callee.clone());
            }
            let _ = span;
            for argument in args {
                collect_expr_calls(&argument.value, callees, waits);
            }
        }
        Expr::CallValue { callee, args, .. } => {
            collect_expr_calls(callee, callees, waits);
            for argument in args {
                collect_expr_calls(&argument.value, callees, waits);
            }
        }
        Expr::List(items, _) | Expr::Tuple(items, _) => {
            for item in items {
                collect_expr_calls(item, callees, waits);
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                collect_expr_calls(key, callees, waits);
                collect_expr_calls(value, callees, waits);
            }
        }
        Expr::Index { value, index, .. } => {
            collect_expr_calls(value, callees, waits);
            collect_expr_calls(index, callees, waits);
        }
        Expr::Element { value, .. } => collect_expr_calls(value, callees, waits),
        Expr::Field { value, .. } => collect_expr_calls(value, callees, waits),
        Expr::Cast { value, .. } | Expr::Try { value, .. } | Expr::Borrow { value, .. } => {
            collect_expr_calls(value, callees, waits)
        }
        Expr::Fallback {
            value, fallback, ..
        } => {
            collect_expr_calls(value, callees, waits);
            collect_expr_calls(fallback, callees, waits);
        }
        Expr::Unary { operand, .. } => collect_expr_calls(operand, callees, waits),
        Expr::Binary { lhs, rhs, .. } => {
            collect_expr_calls(lhs, callees, waits);
            collect_expr_calls(rhs, callees, waits);
        }
        // An anonymous function's body is checked where it is written, and a wait in it is
        // a wait of the anonymous function, not of the body that holds the value
        // (part 13 §13.5.1).
        Expr::Lambda(_)
        | Expr::Int(..)
        | Expr::IntTyped { .. }
        | Expr::FloatTyped { .. }
        | Expr::Float(..)
        | Expr::Str(..)
        | Expr::Bool(..)
        | Expr::None(..)
        | Expr::Var { .. } => {}
    }
}

fn may_suspend_set(
    program: &Program,
) -> (
    std::collections::HashSet<String>,
    std::collections::HashSet<String>,
) {
    let mut calls: Vec<(String, Vec<String>)> = Vec::new();
    let mut suspends: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut asynchronous: std::collections::HashSet<String> = std::collections::HashSet::new();
    for declaration in program.functions() {
        // A declaration that says `async` may suspend, whether or not a wait is written in
        // it: the keyword is a promise about the function, not a description of its body
        // (part 13 §13.5).
        if declaration.asynchronous {
            asynchronous.insert(declaration.name.clone());
            suspends.insert(declaration.name.clone());
        }
        // A wait and a call are looked for wherever they are written in the body: a wait
        // inside a loop or a branch is still a wait of that body, and the caller of the
        // function has to know before it calls it (part 13 §13.5.1).
        let mut callees: Vec<String> = Vec::new();
        let mut waits = false;
        collect_calls(&declaration.body, &mut callees, &mut waits);
        if waits {
            suspends.insert(declaration.name.clone());
        }
        calls.push((declaration.name.clone(), callees));
    }
    loop {
        let before = suspends.len();
        for (name, callees) in &calls {
            if suspends.contains(name) {
                continue;
            }
            if callees.iter().any(|callee| suspends.contains(callee)) {
                suspends.insert(name.clone());
            }
        }
        if suspends.len() == before {
            return (suspends, asynchronous);
        }
    }
}

fn printable(found: &Type) -> bool {
    matches!(
        found,
        Type::Bool | Type::Int(_) | Type::UInt(_) | Type::Float(_) | Type::String
    ) || *found == Type::Error
        // A list of `Int64` prints as `[1, 2, 3]`: the form the interpreter's display function
        // already writes, and the form the language writes a list literal in (part 16 §16.5).
        // `Int64` only, for now: a list of anything else - of texts, of lists, of a struct - is
        // refused with the sentence that names the element type, rather than printed in a form
        // nothing has decided yet.
        || matches!(found, Type::List(element) if **element == Type::Int(crate::types::Width::W64))
}

fn mismatch(expected: &Type, found: &Type, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3016",
        format!("expected `{expected}`, found `{found}`"),
        span,
    )
}

fn binary_error(op: BinOp, left: &Type, right: &Type, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3020",
        format!(
            "`{}` cannot be applied to `{left}` and `{right}`",
            op.symbol()
        ),
        span,
    )
}

fn type_arguments(name: &str, wanted: usize, syntax: &TypeSyntax) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3027",
        format!(
            "`{name}` takes {wanted} type argument{}, and this has {}",
            if wanted == 1 { "" } else { "s" },
            syntax.args.len()
        ),
        syntax.span,
    )
}

fn does_not_fit(value: &str, wanted: &Type, range: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3015",
        format!("the value `{value}` does not fit in `{wanted}`, which holds {range}"),
        span,
    )
}

fn cannot_infer(what: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3021",
        format!("the type of {what} has to come from somewhere: write the type it is"),
        span,
    )
}

#[cfg(test)]
mod builtin_names_tests {
    use super::*;

    /// Every name the list holds is a builtin, and the list is the size it was measured at.
    ///
    /// The first half is the guard: a name that this file lists and `builtin_arity` does not answer for
    /// would be a name the checker in YEV refuses and the compiler accepts.
    #[test]
    fn every_listed_builtin_function_has_an_arity() {
        for name in builtin_function_names() {
            assert!(
                builtin_arity(name).is_some(),
                "`{name}` is listed as a builtin function and `builtin_arity` does not answer for it"
            );
        }
        assert_eq!(
            builtin_function_names().len(),
            43,
            "the list of builtin function names moved; a builtin added to `builtin_arity` belongs here too"
        );
    }
}
