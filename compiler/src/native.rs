//! The native back end of part 31 §31.2: the optimised YIR of a program, as x86-64 machine code.
//!
//! The target is `x86_64-unknown-linux-gnu`, named in [`TARGET`]. What this build emits is
//! assembly, and the host's `as` and `ld` turn it into an executable: that is a **stopgap, not the
//! design**. Part 31 §31.3 to §31.6 give YEV its own assembler and linker in a later phase, and
//! nothing here assumes the host's toolchain stays.
//!
//! Two rules hold the whole back end, and they are the rules the rest of the compiler is held to,
//! one layer further down:
//!
//! - a native build must never answer differently from the interpreter. A construct this back end
//!   cannot emit correctly yet is refused by name ([`Diagnostic`] with [`NOT_COMPILED`]) rather
//!   than emitted as something that runs and is wrong;
//! - a stop reports what the interpreter reports, from the same words: the message a program stops
//!   with is the one the interpreter gives for the same program, so the two paths cannot drift.
//!
//! What this stage compiles is the heap-free subset: `Int64`, `Bool` and `Unit`, the arithmetic and
//! comparisons on them, calls, branches, `return` and `print` of an `Int64` or a `Bool`. Everything
//! else — a `Float64`, a `String`, a list, a map, a set, a struct, an enum, an optional, a tuple, a
//! range, a function value — is refused by name until the stage that emits it.
//!
//! Every value of a function lives in a slot of its frame, and the arithmetic works through
//! registers one instruction at a time: register allocation is not built yet, and a stack slot per
//! value is the allocation this stage has.

use crate::yir::{Constant, Function, Inst, Module, Op, Type, ValueId};
use crate::yma::ascii_literal;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The target this back end emits for, as part 31 §31.2 and §31.7 name it: the architecture, the
/// system and the ABI, because an architecture alone does not say how a call is made.
pub const TARGET: &str = "x86_64-unknown-linux-gnu";

/// What the runtime asks the kernel to do, named by the operation rather than by the number.
///
/// The seam is three parts per call: **what the call is** (this enum), **how the target makes it**
/// ([`Makes`]), and **how failure is reported** ([`Failure`]). A table of five numbers is not enough
/// to describe a second target: on Android arm64 there is no `open` syscall at all - it is `openat`
/// with a leading `AT_FDCWD` - and failure arrives as -1 with `errno` set rather than as -errno in
/// the result register. The portable operation is therefore "open this path", not "make this call
/// with these arguments", which is why the description is per call and not per number.
///
/// One implementation exists: [`X86_64_LINUX`]. The symbol arm is representable so that the next
/// target is a second value rather than a second seam, and it is unimplemented until a target needs
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Read,
    Write,
    Open,
    Close,
    Exit,
}

/// How a target makes a call: a syscall number, or a symbol the program calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Makes {
    /// The number goes in the target's syscall register and the instruction is the target's own.
    Syscall(u64),
    /// A branch to a name the target's library provides. Represented, not implemented: no target
    /// this compiler builds for uses it yet.
    Symbol(&'static str),
}

/// How a target reports that a call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// A negative answer in the result register, the kernel's convention on x86-64.
    NegativeResult,
    /// -1 in the result register with the cause in `errno`: a library's convention, and the one the
    /// two mobile targets report.
    MinusOneWithErrno,
    /// The call does not come back, so there is nothing to check.
    NeverReturns,
}

/// One call as a target makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallSpec {
    pub makes: Makes,
    pub failure: Failure,
}

/// The five calls a target has to describe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calls {
    pub read: CallSpec,
    pub write: CallSpec,
    pub open: CallSpec,
    pub close: CallSpec,
    pub exit: CallSpec,
}

/// The one target this compiler builds for.
pub const X86_64_LINUX: Calls = Calls {
    read: CallSpec {
        makes: Makes::Syscall(0),
        failure: Failure::NegativeResult,
    },
    write: CallSpec {
        makes: Makes::Syscall(1),
        failure: Failure::NegativeResult,
    },
    open: CallSpec {
        makes: Makes::Syscall(2),
        failure: Failure::NegativeResult,
    },
    close: CallSpec {
        makes: Makes::Syscall(3),
        failure: Failure::NegativeResult,
    },
    exit: CallSpec {
        makes: Makes::Syscall(60),
        failure: Failure::NeverReturns,
    },
};

impl Calls {
    /// The number a call is made with, for the target that makes its calls by number.
    pub fn number(&self, call: Call) -> u64 {
        let spec = match call {
            Call::Read => self.read,
            Call::Write => self.write,
            Call::Open => self.open,
            Call::Close => self.close,
            Call::Exit => self.exit,
        };
        match spec.makes {
            Makes::Syscall(number) => number,
            Makes::Symbol(name) => {
                panic!("`{name}` is a symbol call and this target makes calls by number")
            }
        }
    }
}

/// The code a program is refused with when this back end cannot emit it yet.
pub use crate::lower::NOT_COMPILED;

/// What a run says when it divides by zero, in the interpreter's words and under its code.
pub const DIVISION: &str = "error[YEV4016]: division by zero\n";

/// What a run says when it takes a remainder by zero: the interpreter's own sentence under its own
/// code (part 16 §16.2), which is not the division's. A remainder by zero is not a division by zero,
/// and this back end said the division's words for it until a corpus case asked it at run time.
pub const REMAINDER_BY_ZERO: &str = "error[YEV4011]: remainder by zero\n";

/// What a run says when an `Int64` leaves its range, in the interpreter's words and under its code.
pub const OVERFLOW: &str =
    "error[YEV4078]: a run computes an integer outside the range Int64 has\n";

/// What a run says when it names a file it cannot open, in the interpreter's words and under its
/// code: the head, the path, the cause, and the system's own number for the error. The cause is a
/// table because this back end makes its syscalls itself and has no libc to ask, and each entry is
/// the text the interpreter prints for the same number, which is the C library's.
pub const CANNOT_OPEN_HEAD: &str = "error[YEV4034]: cannot open `";
pub const CANNOT_WRITE_HEAD: &str = "error[YEV4035]: cannot write to `";
pub const OPEN_CAUSE: &str = "`: ";
/// The sentence a byte outside 0 to 255 stops with, in two parts around the value: the interpreter's
/// own words and its own number, because a stop on either path must read the same.
/// The sentence a program stops with when it would hold more files open than this back end has room
/// to name: the path, length and mode tables are indexed by descriptor and hold `TABLE_ENTRIES`
/// entries, so a descriptor at or past that has nowhere to be recorded. The interpreter has no such
/// limit - its handle table grows - so this is a stated property of the back ends, the way the arena
/// is (part 16 §16.5), and not a limit of the language.
pub const NO_TABLE_ROOM: &str =
    "error[YEV4082]: this run can name 256 open files, and this open is one past the table\n";
/// How many descriptors the three per-file tables hold. Two kilobytes of eight-byte entries each,
/// and the sentence above says the number because a reader of it should not have to count.
pub const TABLE_ENTRIES: usize = 256;

/// The sentence the interpreter raises for a write to a descriptor it opened for reading, in two
/// parts around the path: the code, the path, and the words. A native back end does not track the
/// mode in its handle, so it reads the flag it kept at open and stops before the write call - the
/// same condition at the same point, which is why the code is the interpreter's `YEV4039` and not
/// the `YEV4035` the failing call would raise.
pub const READ_ONLY_HEAD: &str = "error[YEV4039]: `";
pub const READ_ONLY_TAIL: &str = "` was opened for reading, and this writes to it\n";
pub const BYTE_RANGE_HEAD: &str =
    "error[YEV4079]: `write_bytes` writes bytes, which are 0 to 255, and ";
pub const BYTE_RANGE_TAIL: &str = " is not one\n";
/// How many bytes of a `write_bytes` list are gathered before the run is written. A number chosen,
/// not measured: the scratch is a fixed run in `.bss`, so a list longer than it is written in runs
/// of this size, and the whole list never has to be held beside itself.
pub const WRITE_CHUNK: usize = 4096;
pub const ERRNO_HEAD: &str = " (os error ";
pub const ERRNO_TAIL: &str = ")";
pub const UNKNOWN_ERRNO_HEAD: &str = "Unknown error ";

/// The causes this back end names, by the number the kernel answers with. A number that is not here
/// is printed as `Unknown error <n> (os error <n>)`, which is what the interpreter prints for it too.
pub const ERRNO_CAUSES: &[(i64, &str)] = &[
    (2, "No such file or directory"),
    // A write to a descriptor that was not opened for writing is the failure the two back ends'
    // write path can actually be given a test for (`open` a file read-only, then write it), and it
    // was the one number the table did not name: the run said "Unknown error 9" where the
    // interpreter says the host's words.
    (9, "Bad file descriptor"),
    (13, "Permission denied"),
    (17, "File exists"),
    (20, "Not a directory"),
    (21, "Is a directory"),
    (24, "Too many open files"),
    (28, "No space left on device"),
    (36, "File name too long"),
    (40, "Too many levels of symbolic links"),
];

/// What a run says when it reaches the end of the arena this back end gives it. The interpreter has no
/// such limit, because it allocates from the host, so this is a stated property of this back end, the
/// way the interpreter's statement ceiling is a property of the interpreter (part 16 §16.5).
pub const MEMORY: &str =
    "error[YEV5029]: this run reached the end of the memory this back end gives it: ";
/// What sits between the bytes a run has used and the bytes this back end gave it. The message
/// names both numbers, because a limit that does not say what it reached is a sentence a reader
/// has to guess from.
pub const MEMORY_OF: &str = " of ";
/// What follows the two numbers when an allocation is what the run stopped on: the size it asked
/// for. A limit that names what was reached and not what was wanted leaves the reader to infer
/// which request was too large, and that inference cost four probes once already.
pub const MEMORY_ASKED: &str = ", and this allocation asked for ";
/// The two numbers a stop at the end of the arena names: the bytes the run had been handed and the
/// bytes the arena holds. `None` when the text is not that sentence, so a stop that says the head
/// and not the numbers is not read as one. The size is not compared against this back end's own
/// arena here: each target states its own, and a caller that cares about it reads the number.
pub fn memory_stop(said: &str) -> Option<(usize, usize, Option<usize>)> {
    let rest = said.strip_prefix(MEMORY)?.strip_suffix('\n')?;
    let (used, after) = rest.split_once(MEMORY_OF)?;
    let (size, asked) = match after.split_once(MEMORY_ASKED) {
        Some((size, asked)) => (size, Some(asked.parse::<usize>().ok()?)),
        None => (after, None),
    };
    let used = used.parse::<usize>().ok()?;
    let size = size.parse::<usize>().ok()?;
    if used <= size {
        Some((used, size, asked))
    } else {
        None
    }
}

/// The bytes the arena holds, which is the memory a compiled program has (part 16 §16.5).
/// The refusal a build gets when it asks for a target this back end does not produce.
pub fn unsupported_target(asked: &str) -> crate::diagnostic::Diagnostic {
    crate::diagnostic::Diagnostic::new(
        crate::diagnostic::Phase::Lower,
        "YEV6027",
        format!(
            "this compiler builds for `{TARGET}` and for `{}`, and `{asked}` is neither",
            crate::native_arm64::TARGET
        ),
        crate::span::Span { start: 0, end: 0 },
    )
}

pub const ARENA: usize = 8 * 1024 * 1024;

/// The arena a build was asked for on the command line, or 0 when it was asked for nothing.
///
/// The constant above is the default and stays the default: a program that fits in it fits exactly
/// as it did before this existed. What changed is that a caller can ask for more room, which is the
/// difference between a limit and a wall (part 16 §16.5).
static ARENA_ASKED: AtomicUsize = AtomicUsize::new(0);

/// The arena this build uses: what was asked for, or the default.
pub fn arena_bytes() -> usize {
    let asked = ARENA_ASKED.load(Ordering::Relaxed);
    if asked == 0 {
        ARENA
    } else {
        asked
    }
}

/// The most any program can be given: a reference to the arena is PC-relative with a 32-bit signed
/// displacement, so a size above this one is not a large arena but an address below the one it
/// meant. Nothing has to be laid out to know that, which is why the flag is refused before the
/// source is read (`main.rs`); the edge below this number does need the layout, and the linker
/// refuses that one where it computes the addresses (`YEV6033`).
pub const MAX_ARENA: usize = i32::MAX as usize;

/// Ask for an arena. `None` puts the default back.
pub fn set_arena_bytes(asked: Option<usize>) {
    ARENA_ASKED.store(asked.unwrap_or(0), Ordering::Relaxed);
}

// Whether a build counts the pushes it makes: one count for the pushes that grew a list where it
// was, one for the pushes that copied. A build that asks for them prints them when the program
// ends, which is how a list that never grows is found - a site that never got the end word takes
// the copying path silently, and the design makes that safe rather than visible.
//
// The answer belongs to the thread that builds, not to the process: assembling is what reads it,
// and a test that assembles the same module twice - once as a program is built and once with the
// counters on - must not change what another test's build emits at the same moment.
thread_local! {
    static COUNT_PUSHES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this build counts its pushes.
pub fn count_pushes() -> bool {
    COUNT_PUSHES.with(|asked| asked.get())
}

/// Ask a build to count its pushes, or stop asking.
pub fn set_count_pushes(asked: bool) {
    COUNT_PUSHES.with(|flag| flag.set(asked));
}

/// The most bytes one `read_bytes` call will hold: a file larger than this stops the run rather than
/// answering a shortened file, because a shortened file is a wrong answer and not a small one.
pub const READ_LIMIT: usize = 1024 * 1024;

/// The bytes of the scratch run a read fills: one more than a call answers, so that a file of
/// exactly `READ_LIMIT` bytes is told apart from a file that goes on past it.
pub const READ_SCRATCH: usize = READ_LIMIT + 1;

/// What a run says when the file it read is larger than a run will hold for it. The number after
/// the sentence is the bytes a call holds, so the sentence is true of every file it fires on: a
/// file of exactly that many bytes is read, and only a file that goes on past it stops here.
pub const FILE_SIZE: &str =
    "error[YEV5034]: this run read a file larger than the bytes a run holds for one: ";

/// What a run says when the file's bytes fit in a read but the list of them does not fit in the
/// memory a run has: a list keeps one slot of eight bytes for each byte of the file, so the bytes a
/// call reads and the bytes a run can hold are two different ceilings and a stop names the one it
/// hit. The number after the sentence is the file's size in bytes.
/// The words a report uses when a task fails: the interpreter's, so a stop on either path reads the
/// same (part 13 13.4.6, YEV-CONC-05).
pub const TASK_FAILED_HEAD: &str = " (in task ";
pub const TASK_FAILED_PARENT: &str = ", spawned by task ";
pub const TASK_FAILED_PROGRAM: &str = ", spawned by the program)";
pub const TASK_FAILED_CLOSE: &str = ")";

/// What a run says when a program queues more tasks than it holds at once: the head, then the room
/// the run has, then the identity the refused spawn would have taken. A colon that promises a count
/// and prints none is a sentence that says less than it claims to, so both numbers are written.
pub const TASK_ROOM: &str =
    "error[YEV5040]: this run queued more tasks than it can hold waiting at once: it holds ";
pub const TASK_ROOM_SPAWN: &str = ", and this spawn is ";
pub const TASK_ROOM_CLOSE: &str = "\n";

/// What a run says when a text it reads is larger than the bytes this back end holds for one. The
/// interpreter has no such ceiling, because it reads from the host; this is a stated property of this
/// back end, the way the arena is, and the number after the sentence is the ceiling it hit.
pub const HOLD: &str =
    "error[YEV5037]: this run read a text larger than the bytes a run holds for one: ";

pub const NO_ROOM: &str =
    "error[YEV5035]: this run read a file whose bytes do not fit in the memory it has as a list of values: ";

/// How a key of a map or a value of a set is compared: the kind the runtime's equality routine is
/// given, or nothing when this stage has no equality for the type. A key is compared by what it
/// holds, so two texts with the same bytes are one key even when they are two handles (part 10 §10.3).
pub(crate) fn key_kind(ty: &Type) -> Option<usize> {
    match ty {
        Type::I64 => Some(0),
        Type::Bool => Some(1),
        Type::String => Some(2),
        _ => None,
    }
}

/// What a run says before the report a `panic` or an `assert` carries. The numbers are the
/// interpreter's, so a stop reads the same on either path, and the report itself is the sentence the
/// lowering built (part 12 §12.8).
pub(crate) fn panic_head(assertion: bool) -> String {
    format!(
        "error[{}]: ",
        if assertion {
            crate::interp::ASSERT_CODE
        } else {
            crate::interp::PANIC_CODE
        }
    )
}

/// The sentence a run prints when a computed `Float64` leaves the range: the interpreter's words, with
/// the value that left it named between them (part 07 §7.1).
pub const FLOAT_RANGE_HEAD: &str = "error[YEV4017]: the value `";
pub const FLOAT_RANGE_TAIL: &str =
    "` is outside the range of `Float64`, which holds -1.7976931348623157e308 to 1.7976931348623157e308\n";

/// What a run says when a `Float64` converted to an `Int64` does not fit: the interpreter's sentence,
/// with the value's own text between the two halves (part 07 §7.1).
/// What a conversion that cannot hold its value stops with on a target: the interpreter's sentence
/// under the code the validator gives the same stop (`YEV5021`), which part 16 §16.2 says is the
/// pairing a conversion has - the sentence is the same both ways and the codes differ on purpose.
pub const CONVERT_HEAD: &str = "error[YEV5021]: the value `";

pub const CONVERT_TAIL: &str =
    "` is outside the range of `Int64`, which holds -9223372036854775808 to 9223372036854775807\n";

/// What a run names when a computed `Float64` leaves the range the type holds: the two infinities are
/// the only values that do, and the sentence is the interpreter's (part 07 §7.1).
pub const INF: &str = "inf";
pub const NEG_INF: &str = "-inf";

/// The punctuation a frame of a report is written with, so a native run says what the interpreter
/// says without carrying the program's text (part 12 §12.8).
pub const FRAME_HEAD: &str = " (at `";
pub const FRAME_MIDDLE: &str = "`, line ";
pub const FRAME_TAIL: &str = ")";

/// How many frames a run can name: one more than the call depth the language allows, so the frame of
/// the call that would pass the limit still has a place (part 08 §8.5).
/// What a report calls the body of an anonymous function: the program wrote no name for it, so the
/// lift's own name for the body is not one a report may print (part 08 §8.5, part 12 §12.8).
const ANONYMOUS: &str = "an anonymous function";

const FRAMES: usize = crate::interp::MAX_CALL_DEPTH + 2;

/// How many tasks a run can have queued at once. A task is queued until a `join` drains it or the
/// run ends, so this is the number of tasks a program can have waiting, not the number it can
/// start: a run that queues past it stops with a message rather than losing a task.
pub const TASKS: usize = 4096;

/// Where the identity of the task a frame runs in sits in that frame: its first word, counted from
/// the frame pointer.
///
/// The prologue writes it from `yev_task` for every frame, so a walk reads a frame's task without a
/// symbol and without guessing from the frame's size, and `spawn` is the only thing that changes
/// `yev_task`. `docs/ydi.md` states this number and a test reads the record against this constant, so
/// the stated offset cannot drift from the prologue that writes it.
pub const TASK_WORD: i64 = -8;

/// What a run says when it asks for a range a list does not have. It is the interpreter's sentence,
/// with the numbers this run actually had (part 16 §16.5).
pub const SUBSEQUENCE_HEAD: &str = "error[YEV4032]: `subsequence` copies a range inside 0 to ";
pub const SUBSEQUENCE_MIDDLE: &str = ", and this call asked for ";
pub const SUBSEQUENCE_BETWEEN: &str = " to ";
pub const SUBSEQUENCE_TAIL: &str = "\n";

/// What a run says when it reads a byte a text does not have. It is the interpreter's sentence, with
/// the numbers this run actually had, so a stop on either path reads the same (part 16 §16.5).
pub const TEXT_BYTE_HEAD: &str =
    "error[YEV4052]: `text_byte` reads a byte inside the text, which is ";
pub const TEXT_BYTE_MIDDLE: &str = " bytes long, and position ";
pub const TEXT_BYTE_TAIL: &str = " is not inside it\n";

/// What a run says when a range is not inside the text it is taken from. It is the interpreter's
/// sentence, with the numbers this run actually had (part 16 §16.5).
pub const TEXT_SLICE_HEAD: &str =
    "error[YEV4050]: `text_slice` takes a range inside the text, which is ";
pub const TEXT_SLICE_LONG: &str = " bytes long, and ";
pub const TEXT_SLICE_TO: &str = " to ";
pub const TEXT_SLICE_NOT_ONE: &str = " is not one\n";

/// What a run says when a cut falls inside a character. It is the interpreter's sentence, with the
/// numbers this run actually had (part 16 §16.5).
pub const TEXT_SLICE_CUT_HEAD: &str = "error[YEV4051]: `text_slice` cuts at ";
pub const TEXT_SLICE_CUT_AND: &str = " and ";
pub const TEXT_SLICE_CUT_TAIL: &str = ", and a cut inside a character is not a text\n";

/// What a run says when it reads a position a list does not have. It is the interpreter's sentence,
/// with the numbers this run actually had, so a stop on either path reads the same (part 16 §16.5).
pub const AT_HEAD: &str = "error[YEV4026]: this list has ";
pub const AT_MIDDLE: &str = " values, and this reads position ";
pub const AT_TAIL: &str = "\n";

/// Where a value lives when a program stops: the words of the frame it was written to, or the fact
/// that it was kept in a register and is in no word of the frame at all (`docs/ydi.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Its first word, counted from the frame pointer, and how many words it has.
    Memory { offset: i64, words: usize },
    /// Kept in a register between its definition and its use: not in the frame, and the register's
    /// name is not carried because the very next instruction may reuse it.
    Register,
}

/// One function's frame: its size in bytes, the alignment the stack keeps, and a place per value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The function's name as the source wrote it.
    pub name: String,
    /// The frame's size in bytes, the way the prologue reserves it.
    pub bytes: usize,
    /// The alignment the frame keeps, so a call's stack stays where the target's convention puts it.
    pub alignment: usize,
    /// A place per value, by value number: the frame's own words are not values and have none.
    pub places: Vec<Place>,
}

/// The assembly for a module and the frames it describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// The assembly text.
    pub text: String,
    /// One frame per function, in the order the functions were emitted.
    pub frames: Vec<Frame>,
}

/// The assembly for a module, or the refusal naming the first construct this stage cannot emit.
pub fn assembly(module: &Module) -> Result<String, crate::diagnostic::Diagnostic> {
    assembly_for(module, None)
}

/// Whether a builtin takes memory from the arena. `None` means the classification has not been
/// made, and a freestanding build refuses a builtin it cannot classify rather than assuming the
/// safe answer - an unclassified builtin that allocates would be a program accepted and then
/// stopped inside the allocator, which names the allocator's line and not the program's.
///
/// The registry is `checker::builtin_function_names()`, and the test beside this reads that
/// registry rather than a copy of it: a builtin added there and not classified here fails a test.
pub fn builtin_allocates(name: &str) -> Option<bool> {
    match name {
        // These build a value in the arena: a text, a list, a map, or a copy of one.
        "print" | "int_text" | "float_text" | "float_parse" | "text_slice" | "subsequence"
        | "read_text" | "read_bytes" | "push" | "get" | "keys" | "values" => Some(true),
        // These answer a value the caller already holds, or read or write a file through a handle
        // the program opened; none of them asks the arena for room.
        "some" | "ok" | "err" | "range" | "len" | "has" | "text_length" | "text_byte" | "panic"
        | "assert" | "open" | "create" | "write_text" | "write_bytes" => Some(false),
        // The concurrency surface is not lowered by this back end at all; a freestanding build
        // refuses a program that reaches it, and saying so here keeps the registry covered.
        "spawn" | "join" | "cancel" | "await" | "sleep" | "channel" | "send" | "receive"
        | "close" | "stream" | "next" | "with_timeout" | "group" | "spawn_in" | "join_group"
        | "cancel_group" | "group_live" => Some(false),
        _ => None,
    }
}

/// Whether an instruction takes memory from the arena. The match is exhaustive over `Inst`, so a
/// new instruction does not compile until it is classified here.
pub fn inst_allocates(module: &Module, inst: &Inst) -> bool {
    match inst {
        // A value built in the arena.
        Inst::List { .. }
        | Inst::Build { .. }
        | Inst::Append { .. }
        | Inst::Map { .. }
        | Inst::MapKeys { .. }
        | Inst::MapValues { .. }
        | Inst::Set { .. }
        | Inst::SetValues { .. }
        | Inst::TextSlice { .. }
        | Inst::Subsequence { .. }
        | Inst::ReadText { .. }
        | Inst::ReadBytes { .. }
        | Inst::IntText { .. }
        | Inst::FloatText { .. }
        | Inst::FloatParse { .. }
        // Printing builds the text it writes, so a print is an allocation.
        | Inst::Print { .. } => true,
        // A call reaches a builtin or a function this module lowered; a function's own
        // instructions are checked where they are written, so only a builtin decides here. A call
        // through a value cannot be followed and is refused.
        Inst::Call { function, .. } => {
            if module.functions.iter().any(|f| &f.name == function) {
                // A function this module lowered: its own instructions are checked where they are
                // written, so the call itself adds nothing.
                false
            } else {
                builtin_allocates(function).unwrap_or(true)
            }
        }
        Inst::CallValue { .. } => true,
        // Everything else answers a value the program already holds.
        Inst::Const { .. }
        | Inst::Bin { .. }
        | Inst::Param { .. }
        | Inst::Copy { .. }
        | Inst::Field { .. }
        | Inst::Length { .. }
        | Inst::TextLength { .. }
        | Inst::TextByte { .. }
        | Inst::Open { .. }
        | Inst::WriteText { .. }
        | Inst::WriteBytes { .. }
        | Inst::Release { .. }
        | Inst::At { .. }
        | Inst::MapGet { .. }
        | Inst::MapHas { .. }
        | Inst::SetHas { .. }
        | Inst::Func { .. }
        | Inst::Closure { .. }
        | Inst::Spawn { .. }
        | Inst::Join { .. }
        | Inst::Range { .. }
        | Inst::RangeFrom { .. }
        | Inst::RangeTo { .. }
        | Inst::Tuple { .. }
        | Inst::Element { .. }
        | Inst::Some { .. }
        | Inst::None { .. }
        | Inst::IsSome { .. }
        | Inst::Unwrap { .. }
        | Inst::Convert { .. }
        | Inst::Not { .. }
        | Inst::Case { .. }
        | Inst::IsCase { .. }
        | Inst::CaseField { .. }
        | Inst::Phi { .. }
        | Inst::Jump { .. }
        | Inst::Branch { .. }
        | Inst::Trap { .. }
        | Inst::Panic { .. }
        | Inst::Return { .. } => false,
    }
}

/// The first instruction in the module that takes memory from the arena, as the function and the
/// source line it was written on.
///
/// This is a walk over the lowered module and not over the emitted text. The text cannot answer it:
/// the emitter names a function's jump targets as labels of their own, so a call graph over labels
/// stops at the first branch inside a function, and a builtin that allocates through a helper
/// (`int_text` builds its digits by calling one) looks like a plain call.
pub fn first_allocation(module: &Module) -> Option<(String, u32)> {
    for function in &module.functions {
        for block in &function.blocks {
            for (position, inst) in block.insts.iter().enumerate() {
                if inst_allocates(module, inst) {
                    let line = block.lines.get(position).copied().unwrap_or(0);
                    return Some((function.name.clone(), line));
                }
            }
        }
    }
    None
}

/// The assembly for a freestanding program: no arena, and a refusal at build time for a program
/// that would allocate from one (YEV-RUN-02: parts of the runtime may be omitted).
pub fn assembly_freestanding(module: &Module) -> Result<String, crate::diagnostic::Diagnostic> {
    let text = assembly(module)?;
    freestanding_text(module, text)
}

/// The same refusal and the same empty region, applied to assembly already emitted: a build that
/// asked for watches or a debug table goes through the same check as one that did not.
pub fn freestanding_text(
    module: &Module,
    text: String,
) -> Result<String, crate::diagnostic::Diagnostic> {
    if let Some((function, line)) = first_allocation(module) {
        return Err(crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Phase::Lower,
            "YEV6028",
            format!(
                "a freestanding build is given no arena, and this program allocates: `{function}` at line {line}"
            ),
            crate::span::Span { start: 0, end: 0 },
        ));
    }
    let empty = format!(
        "    .bss\nyev_arena:\n    .space 0\nyev_read_scratch:\n    .space {}\n",
        READ_SCRATCH
    );
    let mut out = text.replace(&arena_directive(), &empty);
    out = out.replace("yev_heap:\n    .quad yev_arena", "yev_heap:\n    .quad 0");
    Ok(out)
}

/// The same assembly, with the line table of a debug build: `debug_file` is the file the program was
/// written in, and every instruction is preceded by the line it was written on (part 31 §31.2). The
/// release build passes `None` and carries no table at all.
pub fn assembly_for(
    module: &Module,
    debug_file: Option<&str>,
) -> Result<String, crate::diagnostic::Diagnostic> {
    Ok(assembly_with_frames(module, debug_file)?.text)
}

/// The assembly and the frames it describes: the layout is the emitter's, so the frames are what it
/// hands a reader rather than something a reader recomputes (`docs/ydi.md`).
pub fn assembly_with_frames(
    module: &Module,
    debug_file: Option<&str>,
) -> Result<Assembly, crate::diagnostic::Diagnostic> {
    emit(module, debug_file, &[])
}

/// The same assembly with a cooperative trap before the first instruction of each line in `breaks`: a
/// `call` to the runtime's hook for that line, which prints the stop and returns (part 31 §31.7).
///
/// A trap is a call inserted into code that did not expect one, so the hook leaves the machine exactly
/// as it found it: the flags, every register it touches, and a stack aligned for the call it makes.
/// `docs/debugger.md` says what each of the three costs and why there is no fourth option.
pub fn assembly_with_breaks(
    module: &Module,
    debug_file: Option<&str>,
    breaks: &[u32],
) -> Result<Assembly, crate::diagnostic::Diagnostic> {
    emit(module, debug_file, breaks)
}

/// The `.bss` block a run's arena lives in, written from the constant and not from a number typed
/// here: a ceiling stated twice is a ceiling that can drift, and the second copy is the one nobody
/// reads. `.bss` is zero-filled and demand-paged, so this is a ceiling on the address space a run may
/// use and not a reservation of physical memory.
fn arena_directive() -> String {
    format!(
        "    .bss\nyev_arena:\n    .space {}\nyev_read_scratch:\n    .space {}\n",
        arena_bytes(),
        READ_SCRATCH
    )
}

fn emit(
    module: &Module,
    debug_file: Option<&str>,
    breaks: &[u32],
) -> Result<Assembly, crate::diagnostic::Diagnostic> {
    emit_with_watches(module, debug_file, breaks, &[])
}

/// The same, watching the names in `watches`: a check after every instruction that writes a slot one of
/// those names is bound to, so a stop is the value changing and not the line that assigns it. Every
/// binding of the name is watched, which is what the record's one-entry-per-binding change bought
/// (part 31 §31.7).
pub fn assembly_with_watches(
    module: &Module,
    debug_file: Option<&str>,
    breaks: &[u32],
    watches: &[String],
) -> Result<Assembly, crate::diagnostic::Diagnostic> {
    emit_with_watches(module, debug_file, breaks, watches)
}

fn emit_with_watches(
    module: &Module,
    debug_file: Option<&str>,
    breaks: &[u32],
    watches: &[String],
) -> Result<Assembly, crate::diagnostic::Diagnostic> {
    // A module that is not a YIR module is refused here rather than emitted: the emitter's own
    // `expect`s say "validated", and a check that only a test runs is not a check the compiler
    // makes (part 16 §16.2).
    if let Err(violation) = crate::yir::validate(module) {
        return Err(crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Phase::Lower,
            violation.code(),
            violation.message.clone(),
            crate::span::Span { start: 0, end: 0 },
        ));
    }
    for function in &module.functions {
        if let Some(reason) = unending(module, function) {
            return Err(crate::diagnostic::Diagnostic::new(
                crate::diagnostic::Phase::Lower,
                NOT_COMPILED,
                crate::native::unending_sentence(&function.name, &reason),
                crate::span::Span { start: 0, end: 0 },
            ));
        }
    }
    let mut out = String::new();
    if let Some(file) = debug_file {
        out.push_str(&format!("    .file 1 {file:?}\n"));
    }
    out.push_str("    .text\n");
    let mut frames: Vec<Frame> = Vec::with_capacity(module.functions.len());
    // What a stop prints, one hook per trap, and the sentences those hooks write. A stop that named
    // only its line would tell a reader nothing they could not read in the source, so each one names
    // the values the frame holds at that line (part 31 §31.7).
    let mut stops = Stops {
        names: watches.to_vec(),
        ..Stops::default()
    };
    for function in &module.functions {
        emit_function(
            &mut out,
            module,
            function,
            debug_file.is_some(),
            breaks,
            &mut frames,
            &mut stops,
        )?;
    }
    // A watchpoint on a name with no slot to check would build and never fire, and a debugger that
    // quietly stops nowhere is worse than one that refuses: a name the record could not place in a frame
    // is refused here, by name, rather than left to be discovered after an hour of waiting.
    for name in watches {
        if !stops.worded.contains(name) {
            return Err(crate::diagnostic::Diagnostic::new(
                crate::diagnostic::Phase::Lower,
                NOT_COMPILED,
                format!(
                    "`{name}` has no slot to watch: every binding of it is kept in a register from its definition to its use, so the value never reaches the frame and a watchpoint on it could never fire"
                ),
                crate::span::Span { start: 0, end: 0 },
            ));
        }
    }
    // The name a frame of a report prints, once per function: the program's name, not the label the
    // machine calls it by, so a report reads what the interpreter's reads (part 12 §12.8).
    out.push_str("    .section .rodata\n");
    for function in &module.functions {
        out.push_str(&format!(
            "yev_function_name_{}:\n    .ascii {}\n",
            label(&function.name),
            ascii_literal(crate::link::written_name(&function.name))
        ));
    }
    out.push_str("    .text\n");
    // The runtime is its own section in a debug build, so the assembler ends the program's line
    // sequence at the program's last instruction instead of at the end of all the code: otherwise
    // every runtime routine is attributed to the program's last line (part 31 §31.2). The runtime
    // writes `.text` of its own for the section its code goes in, so the directive replaces that
    // line rather than preceding it.
    let runtime_section = if debug_file.is_some() {
        "    .section .text.yev_runtime,\"ax\",@progbits\n"
    } else {
        "    .text\n"
    };
    out.push_str(&with_unwind(&runtime(
        module,
        runtime_section,
        &stops.hooks,
        &stops.texts,
        &stops.watches,
        &stops.words,
    )));
    Ok(Assembly { text: out, frames })
}

/// The check a watchpoint makes after a store to a watched slot.
///
/// Two words of `.bss` per watched slot: the value the program last left there, and whether it has written
/// the slot at all. Three cases, and the third is why the second word exists: not yet written, stop;
/// written and different, stop; written and equal, silent. Without it, a program whose first store writes
/// zero would be silent, because zero would equal zero.
///
/// The hook preserves the machine the way a stop does: the flags, every register it touches, and the
/// stack's alignment at the calls it makes.
fn watch_hook(name: &str, label: &str, offset: i64, ty: &Type, stops: &mut Stops) {
    let mut next_text = 0usize;
    let mut text = |bytes: &str| -> (String, usize) {
        let label = format!("{label}_t{next_text}");
        next_text += 1;
        stops
            .texts
            .push_str(&format!("{label}:\n    .ascii {}\n", ascii_literal(bytes)));
        (label, bytes.len())
    };
    let words = format!("yev_watch_words_{name}");
    if stops.worded.insert(name.to_string()) {
        stops.words.push_str(&format!(
            "{words}_value:\n    .quad 0\n{words}_seen:\n    .quad 0\n"
        ));
    }
    let read = format!("mov {offset}(%rbp), %rax");
    stops.watches.push_str(&format!(
        "{label}:\n    lahf\n    push %rax\n    push %rcx\n    push %rdx\n    push %rsi\n    push %rdi\n    push %r8\n    push %r9\n    push %r10\n    push %r11\n    {read}\n    cmp {words}_value(%rip), %rax\n    jne {label}_stop\n    cmpq $0, {words}_seen(%rip)\n    je {label}_stop\n    jmp {label}_done\n{label}_stop:\n    mov %rax, {words}_value(%rip)\n    movq $1, {words}_seen(%rip)\n"
    ));
    let (prefix, prefix_len) = text(&format!("watch {name} = "));
    stops.watches.push_str(&format!(
        "    lea {prefix}(%rip), %rsi\n    mov $2, %rdi\n    mov ${prefix_len}, %rdx\n    call yev_write\n"
    ));
    match ty {
        Type::I64 => {
            let (newline, newline_len) = text("\n");
            stops.watches.push_str(&format!(
                "    {read}\n    mov %rax, %rdi\n    call yev_print_i64_err\n    lea {newline}(%rip), %rsi\n    mov $2, %rdi\n    mov ${newline_len}, %rdx\n    call yev_write\n"
            ));
        }
        Type::Bool => {
            let (yes, yes_len) = text("true\n");
            let (no, no_len) = text("false\n");
            stops.watches.push_str(&format!(
                "    {read}\n    cmpq $0, %rax\n    je {no}_pick\n    lea {yes}(%rip), %rsi\n    mov ${yes_len}, %rdx\n    jmp {yes}_write\n{no}_pick:\n    lea {no}(%rip), %rsi\n    mov ${no_len}, %rdx\n{yes}_write:\n    mov $2, %rdi\n    call yev_write\n"
            ));
        }
        Type::String => {
            let (newline, newline_len) = text("\n");
            stops.watches.push_str(&format!(
                "    {read}\n    mov %rax, %rsi\n    mov -8(%rsi), %rdx\n    mov $2, %rdi\n    call yev_write\n    lea {newline}(%rip), %rsi\n    mov $2, %rdi\n    mov ${newline_len}, %rdx\n    call yev_write\n"
            ));
        }
        other => {
            let (sentence, length) = text(&format!("<{}>\n", other.written()));
            stops.watches.push_str(&format!(
                "    lea {sentence}(%rip), %rsi\n    mov $2, %rdi\n    mov ${length}, %rdx\n    call yev_write\n"
            ));
        }
    }
    stops.watches.push_str(&format!(
        "{label}_done:\n    pop %r11\n    pop %r10\n    pop %r9\n    pop %r8\n    pop %rdi\n    pop %rsi\n    pop %rdx\n    pop %rcx\n    pop %rax\n    sahf\n    ret\n"
    ));
}

/// The stops one build writes: the hook bodies, and the sentences those hooks write. They travel
/// together because a hook is a call and a set of labels, and a label with no sentence would be a stop
/// that prints nothing.
#[derive(Default)]
struct Stops {
    hooks: String,
    texts: String,
    /// One hook per watched slot, and the two words each keeps in `.bss`: the value the program last
    /// left there, and whether it has written the slot at all.
    watches: String,
    words: String,
    /// The names whose words have been written, so a name bound in several functions or at several
    /// slots keeps one pair of words: a watchpoint is on the name's value, and a name has one value at
    /// a time however many slots carry it.
    worded: std::collections::HashSet<String>,
    /// The names being watched, carried here rather than as another parameter of the emitter: the two
    /// travel together, and a hook without its name would be a stop with nothing to print.
    names: Vec<String>,
}

/// What a stop prints, and the machine it has to leave as it found it.
///
/// A trap is a call inserted into code that did not expect one, so three things have to survive it:
/// the flags, through `lahf` before the first push and `sahf` after the last pop, because the
/// instruction after a trap may be a conditional jump reading flags set before it; every register the
/// hook touches, because the emitter keeps values in registers as well as in the frame; and the
/// stack's alignment, because at a trap point `%rsp` is 16-byte aligned and inside the hook it is off
/// by the return address the call pushed, so the nine pushes below are an odd count that leaves it
/// aligned again at every call the hook makes. Nine is what that arithmetic gives.
///
/// A name is printed with its value when the frame holds one, and with its state when it does not:
/// `not yet bound at this line` for a name whose value has no slot yet, and `kept in a register, not
/// in the frame` for one the allocator kept out of the frame. A type the hook cannot render is
/// printed as its type, because a guess at a value is worse than the type.
#[allow(clippy::too_many_arguments)]
fn stop_hook(
    function: &Function,
    line: u32,
    stop_line: u32,
    slot: usize,
    scope: u32,
    layout: &Layout,
    types: &[Type],
    value_slot: &std::collections::HashMap<u32, usize>,
    label: &str,
    text_label: &str,
    stops: &mut Stops,
) {
    let mut next_text = 0usize;
    let mut text = |bytes: &str| -> (String, usize) {
        let name = format!("{text_label}_{next_text}");
        next_text += 1;
        stops
            .texts
            .push_str(&format!("{name}:\n    .ascii {}\n", ascii_literal(bytes)));
        (name, bytes.len())
    };
    stops.hooks.push_str(&format!(
        "{label}:\n    lahf\n    push %rax\n    push %rcx\n    push %rdx\n    push %rsi\n    push %rdi\n    push %r8\n    push %r9\n    push %r10\n    push %r11\n"
    ));
    let (head, head_len) = text(&format!(
        "stop at line {line} in {}\n",
        crate::link::written_name(&function.name)
    ));
    stops.hooks.push_str(&format!(
        "    lea {head}(%rip), %rsi\n    mov $2, %rdi\n    mov ${head_len}, %rdx\n    call yev_write\n"
    ));
    let mut visible: Vec<u32> = vec![scope];
    let mut walking = scope;
    while let Some(parent) = function.scopes.get(walking as usize).copied().flatten() {
        if visible.contains(&parent) {
            break;
        }
        visible.push(parent);
        walking = parent;
    }
    for variable in &function.variables {
        if !visible.contains(&variable.scope) {
            continue;
        }
        // A name is bound where its own `let` is, not where the value it was given was made: the record
        // carries the line the binding is written on, and a stop above that line is a stop before the
        // name exists. The value's own slot cannot answer this, because `let after = at;` emits nothing.
        let bound = match variable.bound {
            Some(bound_line) => bound_line < stop_line,
            None => value_slot
                .get(&variable.value.0)
                .is_some_and(|defined| *defined < slot),
        };
        if !bound {
            let (sentence, length) = text(&format!(
                "    {} = not yet bound at this line\n",
                variable.name
            ));
            stops.hooks.push_str(&format!(
                "    lea {sentence}(%rip), %rsi\n    mov $2, %rdi\n    mov ${length}, %rdx\n    call yev_write\n"
            ));
            continue;
        }
        let (prefix, prefix_len) = text(&format!("    {} = ", variable.name));
        stops.hooks.push_str(&format!(
            "    lea {prefix}(%rip), %rsi\n    mov $2, %rdi\n    mov ${prefix_len}, %rdx\n    call yev_write\n"
        ));
        let value = variable.value.0 as usize;
        if layout.registers.contains(&variable.value.0) {
            let (sentence, length) = text("kept in a register, not in the frame\n");
            stops.hooks.push_str(&format!(
                "    lea {sentence}(%rip), %rsi\n    mov $2, %rdi\n    mov ${length}, %rdx\n    call yev_write\n"
            ));
            continue;
        }
        // The same two guards as the watch loop: a value with no slot has nothing to print, and a
        // value no instruction defines is past the end of the type table, so the name's own type
        // answers what the stop would have read from it.
        let Some(offset) = layout.offsets.get(value).copied() else {
            continue;
        };
        let stop_type = types
            .get(value)
            .cloned()
            .unwrap_or_else(|| variable.ty.clone());
        match &stop_type {
            Type::I64 => {
                let (newline, newline_len) = text("\n");
                stops.hooks.push_str(&format!(
                    "    mov {offset}(%rbp), %rdi\n    call yev_print_i64_err\n    lea {newline}(%rip), %rsi\n    mov $2, %rdi\n    mov ${newline_len}, %rdx\n    call yev_write\n"
                ));
            }
            Type::Bool => {
                let (yes, yes_len) = text("true\n");
                let (no, no_len) = text("false\n");
                stops.hooks.push_str(&format!(
                    "    cmpq $0, {offset}(%rbp)\n    je {no}_pick\n    lea {yes}(%rip), %rsi\n    mov ${yes_len}, %rdx\n    jmp {yes}_write\n{no}_pick:\n    lea {no}(%rip), %rsi\n    mov ${no_len}, %rdx\n{yes}_write:\n    mov $2, %rdi\n    call yev_write\n"
                ));
            }
            Type::String => {
                let (newline, newline_len) = text("\n");
                stops.hooks.push_str(&format!(
                    "    mov {offset}(%rbp), %rsi\n    mov -8(%rsi), %rdx\n    mov $2, %rdi\n    call yev_write\n    lea {newline}(%rip), %rsi\n    mov $2, %rdi\n    mov ${newline_len}, %rdx\n    call yev_write\n"
                ));
            }
            Type::File => {
                // A handle is the descriptor in its slot, and a name that no longer holds the file
                // is the -1 the release writes, so the stop reads one word rather than keeping a
                // second bookkeeping of the same fact (part 11 §11.5). A released handle is never in
                // scope at a stop - its scope has ended - so the only -1 a stop can see is a move.
                let (owned, owned_len) = text("File (owned)\n");
                let (moved, moved_len) = text("File (moved)\n");
                stops.hooks.push_str(&format!(
                    "    mov {offset}(%rbp), %rdi\n    test %rdi, %rdi\n    js {moved}_pick\n    lea {owned}(%rip), %rsi\n    mov ${owned_len}, %rdx\n    jmp {owned}_write\n{moved}_pick:\n    lea {moved}(%rip), %rsi\n    mov ${moved_len}, %rdx\n{owned}_write:\n    mov $2, %rdi\n    call yev_write\n"
                ));
            }
            other => {
                let (sentence, length) = text(&format!("<{}>\n", other.written()));
                stops.hooks.push_str(&format!(
                    "    lea {sentence}(%rip), %rsi\n    mov $2, %rdi\n    mov ${length}, %rdx\n    call yev_write\n"
                ));
            }
        }
    }
    stops.hooks.push_str("    pop %r11\n    pop %r10\n    pop %r9\n    pop %r8\n    pop %rdi\n    pop %rsi\n    pop %rdx\n    pop %rcx\n    pop %rax\n    sahf\n    ret\n");
}

/// The label a function is emitted under: the program's names are not the machine's, and a
/// function called `write` would otherwise be the runtime's.
pub fn label(name: &str) -> String {
    let mut out = String::from("yev_");
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

/// The distinct reasons a function's traps carry, in the order they appear.
pub(crate) fn trap_reasons(function: &Function) -> Vec<String> {
    let mut reasons: Vec<String> = Vec::new();
    for block in &function.blocks {
        for inst in &block.insts {
            if let Inst::Trap { reason } = inst {
                if !reasons.contains(reason) {
                    reasons.push(reason.clone());
                }
            }
        }
    }
    reasons
}

/// Where a trap's reason sits in that list.
pub(crate) fn trap_index(function: &Function, reason: &str) -> usize {
    trap_reasons(function)
        .iter()
        .position(|other| other == reason)
        .unwrap_or(0)
}

/// The label a trap's sentence is emitted under.
fn trap_label(function: &str, index: usize) -> String {
    format!("yev_trap_{function}_{index}")
}

/// What a run says when it reaches a trap: the module's own sentence for it, which is the one the
/// evaluator gives (part 12 §12.8).
pub(crate) fn trap_message(function: &Function, reason: &str) -> String {
    format!(
        "error[{}]: function `{}`: {reason}\n",
        crate::yir_eval::FAULTS[crate::yir_eval::TRAP].0,
        function.name
    )
}

/// The label a program's text is emitted under, so a `String` constant is a handle to it.
fn text_label(function: &str, index: usize) -> String {
    format!("yev_text_{function}_{index}")
}

/// Where a `String` constant of a function sits in the module's text table.
fn text_index(function: &Function, dst: ValueId) -> usize {
    let mut index = 0;
    for block in &function.blocks {
        for inst in &block.insts {
            if let Inst::Const {
                dst: other,
                value: Constant::Str(_),
            } = inst
            {
                if *other == dst {
                    return index;
                }
                index += 1;
            }
        }
    }
    index
}

/// Where every value of a function lives in its frame. A value that holds a tag and its fields takes
/// the slots its fields need, so a case of an enum is one contiguous run of slots with its tag first
/// (part 16 §16.5).
struct Layout {
    offsets: Vec<i64>,
    frame: usize,
    /// The values the emitter keeps in `%r11` between their definition and their one use. Every
    /// other value lives in its slot, and a value not named here is read and written exactly as it
    /// was before there was a register allocator (part 16 §16.3).
    registers: std::collections::HashSet<u32>,
}

impl Layout {
    fn of(module: &Module, types: &[Type], registers: std::collections::HashSet<u32>) -> Layout {
        let mut offsets = Vec::with_capacity(types.len());
        // The frame's first word is the task the frame runs in, not a value's: every value's place
        // is below it, and a walk that reads the word at [`TASK_WORD`] reads the identity and never
        // a value (`docs/ydi.md`).
        let mut used = 1usize;
        for ty in types {
            used += slots_of(module, ty);
            offsets.push(-(used as i64) * 8);
        }
        // The frame is a whole number of 16-byte units, so the stack stays where the target's own
        // convention puts it when a call is made.
        let frame = (used * 8).div_ceil(16) * 16;
        Layout {
            offsets,
            frame,
            registers,
        }
    }

    /// The register a value lives in, when the allocator kept it in one.
    fn register(&self, value: ValueId) -> Option<&'static str> {
        if self.registers.contains(&value.0) {
            Some("%r11")
        } else {
            None
        }
    }

    /// Where a value is read from: the register it lives in, or its slot.
    fn read(&self, value: ValueId) -> String {
        match self.register(value) {
            Some(register) => register.to_string(),
            None => self.slot(value),
        }
    }

    /// The slot a value starts at, counted down from the frame pointer.
    fn slot(&self, value: ValueId) -> String {
        format!("{}(%rbp)", self.offsets[value.0 as usize])
    }

    /// The slot a field of a value lives in, counted on from the value's own slot.
    fn field(&self, value: ValueId, index: usize) -> String {
        format!(
            "{}(%rbp)",
            self.offsets[value.0 as usize] + 8 * (index as i64 + 1)
        )
    }
}

/// How many slots a value of a type takes.
pub(crate) fn slots_of(module: &Module, ty: &Type) -> usize {
    match ty {
        Type::Enum(name) => module
            .enums
            .iter()
            .find(|other| &other.name == name)
            .map(|other| {
                1 + other
                    .cases
                    .iter()
                    .map(|(_, fields)| {
                        fields
                            .iter()
                            .map(|field| slots_of(module, field))
                            .sum::<usize>()
                    })
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(1),
        Type::Struct(name) => module
            .structs
            .iter()
            .find(|other| &other.name == name)
            .map(|other| {
                1 + other
                    .fields
                    .iter()
                    .map(|(_, field)| slots_of(module, field))
                    .sum::<usize>()
            })
            .unwrap_or(1),
        // An optional is a tag and, when it holds one, the value: the tag says which, and the payload
        // is read only where the tag says it is there (part 07 §7.3).
        Type::Optional(inner) => 1 + slots_of(module, inner),
        // The first slot of a value is the one `slot` names and `field` counts on from, so a tuple
        // takes that slot and then one run per element (part 16 §16.5).
        Type::Tuple(elements) => {
            1 + elements
                .iter()
                .map(|element| slots_of(module, element))
                .sum::<usize>()
        }
        // A range holds the two bounds it was written with, so walking it again walks it again
        // (part 07 §7.2).
        Type::Range => 3,
        // A task is the identity the runtime gave it: one word, and the frame of the task it names
        // is found through the identity, not through the handle (`docs/ydi.md`).
        Type::Task(_) => 1,
        _ => 1,
    }
}

/// The type of every value a function defines, in the order the instructions define them.
pub(crate) fn types_of(
    module: &Module,
    function: &Function,
) -> Result<Vec<Type>, crate::diagnostic::Diagnostic> {
    let mut types: Vec<Type> = Vec::new();
    let set = |value: ValueId, ty: Type, types: &mut Vec<Type>| {
        let position = value.0 as usize;
        if types.len() <= position {
            types.resize(position + 1, Type::Unit);
        }
        types[position] = ty;
    };
    for block in &function.blocks {
        for inst in &block.insts {
            match inst {
                Inst::Const { dst, value } => set(*dst, constant_type(value), &mut types),
                Inst::Param { dst, index } => {
                    set(*dst, function.params[*index].clone(), &mut types)
                }
                Inst::Copy { dst, value } => set(*dst, types[value.0 as usize].clone(), &mut types),
                Inst::Bin { dst, op, lhs, .. } => {
                    set(*dst, op.result(&types[lhs.0 as usize]), &mut types)
                }
                Inst::Not { dst, .. } => set(*dst, Type::Bool, &mut types),
                Inst::Case {
                    dst, enumeration, ..
                } => set(*dst, Type::Enum(enumeration.clone()), &mut types),
                Inst::IsCase { dst, .. } => set(*dst, Type::Bool, &mut types),
                Inst::Range { dst, .. } => set(*dst, Type::Range, &mut types),
                Inst::List { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::Length { dst, .. } => set(*dst, Type::I64, &mut types),
                Inst::TextLength { dst, .. } => set(*dst, Type::I64, &mut types),
                Inst::TextByte { dst, .. } => set(*dst, Type::I64, &mut types),
                Inst::TextSlice { dst, .. } => set(*dst, Type::String, &mut types),
                Inst::IntText { dst, .. } => set(*dst, Type::String, &mut types),
                Inst::Open { dst, .. } => set(*dst, Type::File, &mut types),
                Inst::ReadText { dst, .. } => set(*dst, Type::String, &mut types),
                Inst::FloatText { dst, .. } => set(*dst, Type::String, &mut types),
                Inst::FloatParse { dst, .. } => {
                    set(*dst, Type::Optional(Box::new(Type::F64)), &mut types)
                }
                Inst::ReadBytes { dst, .. } => set(
                    *dst,
                    Type::Optional(Box::new(Type::List(Box::new(Type::I64)))),
                    &mut types,
                ),
                Inst::Subsequence { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::Map { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::MapGet { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::MapHas { dst, .. } => set(*dst, Type::Bool, &mut types),
                Inst::Set { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::SetHas { dst, .. } => set(*dst, Type::Bool, &mut types),
                Inst::SetValues { dst, set: source } => {
                    let Type::Set(element) = types[source.0 as usize].clone() else {
                        unreachable!("the lowering only reads the values of a set")
                    };
                    set(*dst, Type::List(element), &mut types)
                }
                Inst::MapKeys { dst, map } => {
                    let Type::Map(key, _) = types[map.0 as usize].clone() else {
                        unreachable!("the lowering only reads the keys of a map")
                    };
                    set(*dst, Type::List(key), &mut types)
                }
                Inst::MapValues { dst, map } => {
                    let Type::Map(_, value) = types[map.0 as usize].clone() else {
                        unreachable!("the lowering only reads the values of a map")
                    };
                    set(*dst, Type::List(value), &mut types)
                }
                Inst::Append { dst, value, .. } => {
                    set(*dst, types[value.0 as usize].clone(), &mut types)
                }
                Inst::At { dst, value, .. } => {
                    let Type::List(element) = types[value.0 as usize].clone() else {
                        unreachable!("the lowering only reads a list by position")
                    };
                    set(*dst, *element, &mut types);
                }
                Inst::Build { dst, name, .. } => set(*dst, Type::Struct(name.clone()), &mut types),
                Inst::Field { dst, value, index } => {
                    let Type::Struct(name) = types[value.0 as usize].clone() else {
                        return Err(refuse(
                            &Inst::Field {
                                dst: *dst,
                                value: *value,
                                index: *index,
                            },
                            function,
                        ));
                    };
                    let field = module
                        .structs
                        .iter()
                        .find(|other| other.name == name)
                        .and_then(|other| other.fields.get(*index))
                        .map(|(_, ty)| ty.clone());
                    // A field past the declaration is a refusal and not `Unit`: `Unit` means the
                    // value is nothing, and a consumer that turns a type into a width would take a
                    // wrong index for a one-slot answer rather than for a defect.
                    let Some(field) = field else {
                        return Err(not_a_value(
                            format!("a field read at index {} of `{name}` in `{}`, which declares no such field", index, function.name),
                        ));
                    };
                    set(*dst, field, &mut types);
                }
                Inst::Some { dst, value } => set(
                    *dst,
                    Type::Optional(Box::new(types[value.0 as usize].clone())),
                    &mut types,
                ),
                Inst::None { dst, ty } => set(*dst, ty.clone(), &mut types),
                Inst::IsSome { dst, .. } => set(*dst, Type::Bool, &mut types),
                Inst::Unwrap { dst, value } => {
                    let Type::Optional(inner) = types[value.0 as usize].clone() else {
                        return Err(refuse(
                            &Inst::Unwrap {
                                dst: *dst,
                                value: *value,
                            },
                            function,
                        ));
                    };
                    set(*dst, *inner, &mut types);
                }
                Inst::Tuple { dst, values } => set(
                    *dst,
                    Type::Tuple(
                        values
                            .iter()
                            .map(|value| types[value.0 as usize].clone())
                            .collect(),
                    ),
                    &mut types,
                ),
                Inst::Element { dst, value, index } => {
                    let Type::Tuple(elements) = types[value.0 as usize].clone() else {
                        return Err(refuse(
                            &Inst::Element {
                                dst: *dst,
                                value: *value,
                                index: *index,
                            },
                            function,
                        ));
                    };
                    let Some(element) = elements.get(*index).cloned() else {
                        return Err(not_a_value(format!(
                            "a position read at index {} of a tuple of {} in `{}`",
                            index,
                            elements.len(),
                            function.name
                        )));
                    };
                    set(*dst, element, &mut types);
                }
                Inst::RangeFrom { dst, .. } | Inst::RangeTo { dst, .. } => {
                    set(*dst, Type::I64, &mut types)
                }
                Inst::CaseField {
                    dst,
                    value,
                    case,
                    index,
                } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Enum(name) = found else {
                        return Err(refuse(
                            &Inst::CaseField {
                                dst: *dst,
                                value: *value,
                                case: case.clone(),
                                index: *index,
                            },
                            function,
                        ));
                    };
                    let field = module
                        .enums
                        .iter()
                        .find(|other| other.name == name)
                        .and_then(|other| other.cases.iter().find(|(named, _)| named == case))
                        .and_then(|(_, fields)| fields.get(*index))
                        .cloned();
                    let Some(field) = field else {
                        return Err(not_a_value(format!(
                            "field {} of the case `{case}` in `{}`, which the declaration does not \
                             have",
                            index, function.name
                        )));
                    };
                    set(*dst, field, &mut types);
                }
                Inst::Phi { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::Func { dst, ty, .. } | Inst::Closure { dst, ty, .. } => {
                    set(*dst, ty.clone(), &mut types)
                }
                Inst::CallValue { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::Convert { dst, to, .. } => set(*dst, to.clone(), &mut types),
                Inst::Call { dst, function, .. } => {
                    let callee = module
                        .functions
                        .iter()
                        .find(|other| &other.name == function)
                        .expect("validated: a call names a function the module declares");
                    set(*dst, callee.result.clone(), &mut types)
                }
                Inst::Spawn { dst, function, .. } => {
                    let callee = module
                        .functions
                        .iter()
                        .find(|other| &other.name == function)
                        .expect("validated: a spawn names a function the module declares");
                    set(
                        *dst,
                        Type::Task(Box::new(callee.result.clone())),
                        &mut types,
                    )
                }
                // An instruction that defines nothing says nothing about a value's type, and the
                // ones this stage cannot emit are refused where they are emitted.
                Inst::Join { .. }
                | Inst::Print { .. }
                | Inst::WriteText { .. }
                | Inst::WriteBytes { .. }
                | Inst::Release { .. }
                | Inst::Jump { .. }
                | Inst::Branch { .. }
                | Inst::Return { .. }
                | Inst::Trap { .. }
                | Inst::Panic { .. } => {}
            }
        }
    }
    Ok(types)
}

/// What a constant is, as a type.
fn constant_type(value: &Constant) -> Type {
    match value {
        Constant::Int(_) => Type::I64,
        Constant::Float(_) => Type::F64,
        Constant::Bool(_) => Type::Bool,
        Constant::Unit => Type::Unit,
        Constant::Str(_) => Type::String,
    }
}

/// The refusal for an instruction this stage cannot emit.
fn refuse(inst: &Inst, function: &Function) -> crate::diagnostic::Diagnostic {
    let what = match inst {
        Inst::Bin { op, .. } => format!("`{}` in a native build", op.written()),
        Inst::Not { .. } => "`!` in a native build".to_string(),
        Inst::Const { value, .. } => {
            format!("a `{}` constant in a native build", constant_name(value))
        }
        Inst::Param { .. } => "a parameter in a native build".to_string(),
        Inst::Call { .. } => "a call in a native build".to_string(),
        Inst::Spawn { .. } => "a spawn in a native build".to_string(),
        Inst::Join { .. } => "a join in a native build".to_string(),
        Inst::Print { .. } => "`print` in a native build".to_string(),
        Inst::Copy { .. } => "a copy in a native build".to_string(),
        Inst::Build { .. } => "a struct built in a native build".to_string(),
        Inst::Field { .. } => "a field read in a native build".to_string(),
        Inst::List { .. } => "a list in a native build".to_string(),
        Inst::Length { .. } => "`len` in a native build".to_string(),
        Inst::TextLength { .. } => "`text_length` in a native build".to_string(),
        Inst::TextByte { .. } => "`text_byte` in a native build".to_string(),
        Inst::TextSlice { .. } => "`text_slice` in a native build".to_string(),
        Inst::IntText { .. } => "`int_text` in a native build".to_string(),
        Inst::FloatText { .. } => "`float_text` in a native build".to_string(),
        Inst::FloatParse { .. } => "`float_parse` in a native build".to_string(),
        Inst::ReadBytes { .. } => "`read_bytes` in a native build".to_string(),
        Inst::Open { .. } => "`open` in a native build".to_string(),
        Inst::ReadText { .. } => "`read_text` in a native build".to_string(),
        Inst::WriteText { .. } => "`write_text` in a native build".to_string(),
        Inst::WriteBytes { .. } => "`write_bytes` in a native build".to_string(),
        Inst::Release { .. } => "a released handle in a native build".to_string(),
        Inst::At { .. } => "a position read in a native build".to_string(),
        Inst::Subsequence { .. } => "`subsequence` in a native build".to_string(),
        Inst::Append { .. } => "`push` in a native build".to_string(),
        Inst::Set { .. } => "a set in a native build".to_string(),
        Inst::Func { .. } => "a function value in a native build".to_string(),
        Inst::Closure { .. } => "an anonymous function in a native build".to_string(),
        Inst::CallValue { .. } => "a call through a value in a native build".to_string(),
        Inst::SetHas { .. } => "a set lookup in a native build".to_string(),
        Inst::SetValues { .. } => "a set's values in a native build".to_string(),
        Inst::Map { .. } => "a map in a native build".to_string(),
        Inst::MapGet { .. } => "a map lookup in a native build".to_string(),
        Inst::MapHas { .. } => "a map key test in a native build".to_string(),
        Inst::MapKeys { .. } => "a map's keys in a native build".to_string(),
        Inst::MapValues { .. } => "a map's values in a native build".to_string(),
        Inst::Range { .. } => "a range in a native build".to_string(),
        Inst::RangeFrom { .. } => "a range's start in a native build".to_string(),
        Inst::RangeTo { .. } => "a range's end in a native build".to_string(),
        Inst::Tuple { .. } => "a tuple in a native build".to_string(),
        Inst::Element { .. } => "an element of a tuple in a native build".to_string(),
        Inst::Some { .. } => "an optional in a native build".to_string(),
        Inst::None { .. } => "an optional in a native build".to_string(),
        Inst::IsSome { .. } => "an optional test in a native build".to_string(),
        Inst::Unwrap { .. } => "`??` in a native build".to_string(),
        Inst::Convert { .. } => "a conversion in a native build".to_string(),
        Inst::Case { .. } => "an enum case in a native build".to_string(),
        Inst::IsCase { .. } => "a case test in a native build".to_string(),
        Inst::CaseField { .. } => "a case field in a native build".to_string(),
        Inst::Phi { .. } => "a value a block was entered with in a native build".to_string(),
        Inst::Jump { .. } => "a jump in a native build".to_string(),
        Inst::Branch { .. } => "a branch in a native build".to_string(),
        Inst::Trap { .. } => "a trap in a native build".to_string(),
        Inst::Panic { .. } => "`panic` in a native build".to_string(),
        Inst::Return { .. } => "a return in a native build".to_string(),
    };
    crate::diagnostic::Diagnostic::new(
        crate::diagnostic::Phase::Lower,
        NOT_COMPILED,
        format!(
            "{what} is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
            function.name
        ),
        crate::span::Span { start: 0, end: 0 },
    )
}

/// A refusal for a value whose type the map cannot answer, which is a defect in the module rather
/// than a construct this back end has not written: the two are different sentences because one of
/// them a program can be blamed for and the other cannot.
fn not_a_value(what: String) -> crate::diagnostic::Diagnostic {
    crate::diagnostic::Diagnostic::new(
        crate::diagnostic::Phase::Lower,
        NOT_COMPILED,
        format!("{what}: the value's type is not in the module's own declarations"),
        crate::span::Span { start: 0, end: 0 },
    )
}

/// What a constant is called, for a refusal.
fn constant_name(value: &Constant) -> &'static str {
    match value {
        Constant::Int(_) => "Int64",
        Constant::Float(_) => "Float64",
        Constant::Bool(_) => "Bool",
        Constant::Unit => "Unit",
        Constant::Str(_) => "String",
    }
}

/// One function, as a label, a frame and the instructions of its blocks.
fn emit_function(
    out: &mut String,
    module: &Module,
    function: &Function,
    debug: bool,
    breaks: &[u32],
    frames: &mut Vec<Frame>,
    stops: &mut Stops,
) -> Result<(), crate::diagnostic::Diagnostic> {
    let types = types_of(module, function)?;
    let layout = Layout::of(module, &types, registers_for(function, &types, module));
    // The frame the emitter reserves, and where each value in it lives: the register set is the
    // allocator's, so a value it kept in a register says so rather than naming a word that was
    // never written (`docs/ydi.md`).
    let mut places: Vec<Place> = Vec::with_capacity(layout.offsets.len());
    for (value, offset) in layout.offsets.iter().enumerate() {
        if layout.registers.contains(&(value as u32)) {
            places.push(Place::Register);
        } else {
            places.push(Place::Memory {
                offset: *offset,
                words: slots_of(module, &types[value]),
            });
        }
    }
    frames.push(Frame {
        name: function.name.clone(),
        bytes: layout.frame,
        alignment: 16,
        places,
    });
    let frame = layout.frame;
    let name = label(&function.name);
    // The frame is described as it is built, so a debugger or a profiler can walk the frames of a
    // running program instead of guessing where the return address is: the assembler turns these
    // into the `.eh_frame` entries that are part 31 §31.2's unwind information.
    out.push_str(&format!("    .globl {name}\n{name}:\n    .cfi_startproc\n"));
    // The frame the back end writes belongs to no source line, and the line table says so: the
    // first `.loc` is line 0, and the body's own line follows it (part 31 §31.2, `docs/ydi.md`).
    // A prologue attributed to the line the function opens on would put the frame at a line a
    // person wrote, and a debugger would show that line for a frame that is nobody's.
    let mut written_line: Option<u32> = None;
    if debug {
        out.push_str("    .loc 1 0 0\n");
        written_line = Some(0);
    }
    // Each state change is written where it becomes true, not after the pair: the push is what
    // moves the canonical frame address and saves the caller's frame pointer, and the move is what
    // makes the frame pointer the frame address. A sample taken between them has to unwind right
    // (part 31 §31.2).
    out.push_str("    push %rbp\n    .cfi_def_cfa_offset 16\n    .cfi_offset %rbp, -16\n");
    out.push_str("    mov %rsp, %rbp\n    .cfi_def_cfa_register %rbp\n");
    if frame > 0 {
        out.push_str(&format!("    sub ${frame}, %rsp\n"));
    }
    // The task this frame runs in, from the identity the run holds: a frame entered by a call
    // inherits the caller's task and a frame entered by a `spawn` is the child's, because `spawn`
    // is what moves `yev_task` and nothing else does. The root frame is written the same way and
    // reads 0, the identity reserved for the program itself (`docs/ydi.md`).
    out.push_str(&format!(
        "    mov yev_task(%rip), %rax\n    mov %rax, {}(%rbp)\n",
        TASK_WORD
    ));
    // The language's call-depth limit is the language's, not the process's stack: a frame entered
    // past it stops the run with the interpreter's sentence rather than letting the machine run out
    // of stack, which would be a crash and not an answer (part 08 §8.5).
    out.push_str(&format!(
        "    mov yev_depth(%rip), %rcx\n    add $1, %rcx\n    mov %rcx, yev_depth(%rip)\n    \
         cmp ${}, %rcx\n    jae yev_depth_{name}\n",
        crate::interp::MAX_CALL_DEPTH + 1
    ));
    let done = format!("{name}_done");
    // A `phi` is not an instruction the machine runs: the block that enters writes the value it
    // brings into the phi's slot before it goes, and the phi itself emits nothing.
    let mut entering: std::collections::HashMap<u32, Vec<(u32, ValueId, ValueId)>> =
        std::collections::HashMap::new();
    for block in &function.blocks {
        for inst in &block.insts {
            if let Inst::Phi { dst, incoming, .. } = inst {
                for (from, value) in incoming {
                    entering
                        .entry(block.id.0)
                        .or_default()
                        .push((from.0, *dst, *value));
                }
            }
        }
    }
    // A label per slot, so the pass that places the bytes can say where each slot begins. The
    // numbering is the debug file's: slot 0 is the frame, and every instruction in the function
    // takes the next number in block order, the instructions a `phi` emits nothing for included.
    let mut slot = 1usize;
    // Where each value is defined, by slot: a name whose value has no slot yet at a stop is a name
    // the program has not bound at that line, and saying so is the difference between a missing name
    // and a wrong value.
    let mut value_slot: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    {
        let mut counting = 1usize;
        for block in &function.blocks {
            for inst in &block.insts {
                if let Some(value) = inst.defined() {
                    value_slot.entry(value.0).or_insert(counting);
                }
                counting += 1;
            }
        }
    }
    let mut trap_count = 0usize;
    // Every slot a watched name is bound to, and the hook that checks it: the record names one slot per
    // binding, so a name a loop reassigns is watched at every slot it is given.
    let mut watched: Vec<(String, i64)> = Vec::new();
    for variable in &function.variables {
        if !stops.names.contains(&variable.name) {
            continue;
        }
        let value = variable.value.0 as usize;
        if layout.registers.contains(&variable.value.0) {
            continue;
        }
        // A value with no slot has nothing to watch, and a hook placed at the offset a missing
        // entry defaulted to would watch a slot the name was never bound to: a watch that fires
        // on someone else's value is worse than one that does not fire at all. The same for the
        // type table, which is indexed by value and covers only the values an instruction
        // defines - a name bound to a value no instruction defines is past its end, and the
        // name's own declared type is what the hook needs.
        let Some(offset) = layout.offsets.get(value).copied() else {
            // A watch on a name with no slot cannot fire, and a build that returned silently would
            // leave the caller waiting for a stop that can never come. The refusal is the lowering's
            // own code and sentence, because it is the same fact: the name never reaches the frame.
            return Err(crate::diagnostic::Diagnostic::new(
                crate::diagnostic::Phase::Lower,
                "YEV5028",
                format!(
                    "`{}` has no slot to watch: its value is never placed in the frame, so a \
                     watchpoint on it could never fire",
                    variable.name
                ),
                crate::span::Span { start: 0, end: 0 },
            ));
        };
        if watched.iter().any(|(_, other)| *other == offset) {
            continue;
        }
        let ty = types
            .get(value)
            .cloned()
            .unwrap_or_else(|| variable.ty.clone());
        let label = format!("yev_watch_{}_{}", variable.name, offset.unsigned_abs());
        watch_hook(&variable.name, &label, offset, &ty, stops);
        watched.push((label, offset));
    }
    for block in &function.blocks {
        out.push_str(&format!("{}_b{}:\n", name, block.id.0));
        let last = block.insts.len().saturating_sub(1);
        for (position, inst) in block.insts.iter().enumerate() {
            out.push_str(&format!(".L{name}_s{slot}:\n"));
            slot += 1;
            if debug {
                let line = block.lines.get(position).copied().unwrap_or(0);
                if written_line != Some(line) {
                    out.push_str(&format!("    .loc 1 {line} 0\n"));
                    written_line = Some(line);
                    // The trap for this line, before the first instruction it carries: a breakpoint
                    // is where a line begins, so a line of three instructions is one stop (part 31
                    // §31.7).
                    if breaks.contains(&line) {
                        trap_count += 1;
                        let label = format!("yev_break_{name}_{trap_count}");
                        out.push_str(&format!("    call {label}\n"));
                        let scope = block.scopes.get(position).copied().unwrap_or(0);
                        stop_hook(
                            function,
                            line,
                            line,
                            slot - 1,
                            scope,
                            &layout,
                            &types,
                            &value_slot,
                            &label,
                            &format!("yev_stop_{name}_{trap_count}"),
                            stops,
                        );
                    }
                }
            }
            if position == last {
                for successor in successors(inst) {
                    for (from, phi, value) in entering.get(&successor).into_iter().flatten() {
                        if *from != block.id.0 {
                            continue;
                        }
                        // A phi edge carries the value whole, so every slot moves and not only
                        // the first. One slot was written for every edge until a struct of two
                        // `Int64`s carried through a loop answered `0` five times on the module
                        // path and `2, 3, 5, 8, 13` in the interpreter: the second slot was never
                        // moved, so the field read the slot the phi left behind.
                        let carried = slots_of(module, &types[value.0 as usize]);
                        for carried_slot in 0..carried {
                            let from = if carried_slot == 0 {
                                layout.slot(*value)
                            } else {
                                layout.field(*value, carried_slot - 1)
                            };
                            let to = if carried_slot == 0 {
                                layout.slot(*phi)
                            } else {
                                layout.field(*phi, carried_slot - 1)
                            };
                            out.push_str(&format!("    mov {from}, %rax\n    mov %rax, {to}\n"));
                        }
                        // A phi write is a store no instruction claims, so the check has to be written
                        // here too: a loop's variable is carried to the next pass by this store.
                        let place = layout.offsets.get(phi.0 as usize).copied();
                        if let Some((label, _)) =
                            watched.iter().find(|(_, offset)| place == Some(*offset))
                        {
                            out.push_str(&format!("    call {label}\n"));
                        }
                    }
                }
            }
            emit_inst(out, module, function, &types, &layout, inst, &done)?;
            // A watchpoint is a check after the store, and the store is the instruction that says it
            // writes this slot: the same `defined()` YDI records a name's slot from, so a new
            // instruction shape cannot escape the check without breaking the record first.
            if let Some(defined) = inst.defined() {
                let place = layout.offsets.get(defined.0 as usize).copied();
                if let Some((label, _)) = watched.iter().find(|(_, offset)| place == Some(*offset))
                {
                    out.push_str(&format!("    call {label}\n"));
                }
            }
        }
    }
    out.push_str(&format!(
        "{done}:\n    mov yev_depth(%rip), %rcx\n    sub $1, %rcx\n    mov %rcx, yev_depth(%rip)\n    \
         mov %rbp, %rsp\n    pop %rbp\n    .cfi_def_cfa %rsp, 8\n    .cfi_restore %rbp\n    \
         ret\n    .cfi_endproc\n"
    ));
    // The function's last byte, so a slot's bytes can be measured to the end of the code it belongs
    // to: the epilogue is part of the last slot's instruction's work, and a slot map that stopped
    // short of it would leave the tail of every function undescribed.
    out.push_str(&format!(".L{name}_end:\n"));
    // The sentence of every trap in this function, where a stop would be reached (part 12 §12.8).
    for (index, reason) in trap_reasons(function).iter().enumerate() {
        let trap = trap_message(function, reason);
        out.push_str(&format!(
            "    .section .rodata\n{}:\n    .ascii {trap:?}\n    .text\n",
            trap_label(&name, index)
        ));
    }
    // What a run says when it is entered past the limit, naming the function it was entering.
    let written = crate::link::written_name(&function.name);
    let message = format!(
        "error[YEV4005]: maximum call depth ({}) reached in `{written}`; is a recursive call missing its base case?\n",
        crate::interp::MAX_CALL_DEPTH
    );
    out.push_str(&format!(
        "    .section .rodata\nyev_depth_message_{name}:\n    .ascii {message:?}\n    .text\n\
         yev_depth_{name}:\n    lea yev_depth_message_{name}(%rip), %rsi\n    mov ${}, %rdx\n    jmp yev_fault\n",
        message.len()
    ));
    Ok(())
}

/// The values the emitter keeps in `%r11` between their definition and their one use.
///
/// A value qualifies only when the register is provably safe to hold it, and every other value keeps
/// its slot, which stays the home of every value in this stage. The rule: the value is one slot wide;
/// a constant in a block defines it; exactly one instruction in the whole function reads it, so
/// nothing else can reach the slot the definition no longer writes; that instruction is one whose
/// arm asks [`Layout::read`] rather than naming a slot; it stands after the definition in the same
/// block; and nothing between them is a call, which clobbers the register, or a branch, which leaves
/// the block. There is one register, so one value is in it at a time and a candidate whose use comes
/// before the live value is released is refused. A refusal costs nothing and a wrong allocation is a
/// silently wrong program (part 16 §16.3).
fn registers_for(
    function: &Function,
    types: &[Type],
    module: &Module,
) -> std::collections::HashSet<u32> {
    let mut uses: std::collections::HashMap<u32, Vec<(usize, usize)>> =
        std::collections::HashMap::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (position, inst) in block.insts.iter().enumerate() {
            for value in inst.uses() {
                uses.entry(value.0)
                    .or_default()
                    .push((block_index, position));
            }
        }
    }
    let mut chosen = std::collections::HashSet::new();
    for (block_index, block) in function.blocks.iter().enumerate() {
        // One register: the position of the use that releases it.
        let mut busy_until: Option<usize> = None;
        for (position, inst) in block.insts.iter().enumerate() {
            if matches!(busy_until, Some(until) if position > until) {
                busy_until = None;
            }
            let Inst::Const { dst, .. } = inst else {
                continue;
            };
            if busy_until.is_some() || slots_of(module, &types[dst.0 as usize]) != 1 {
                continue;
            }
            // `%r11` is a general-purpose register and a `Float64` lives in an XMM one: a `movsd`
            // cannot name `%r11`, so a float keeps its slot until there is an allocator for the
            // other register file.
            if matches!(types[dst.0 as usize], Type::F64) {
                continue;
            }
            let Some(places) = uses.get(&dst.0) else {
                continue;
            };
            if places.len() != 1 {
                continue;
            }
            let (use_block, use_position) = places[0];
            if use_block != block_index || use_position <= position {
                continue;
            }
            // Nothing between the definition and the use may call anything: `%r11` is
            // caller-saved, and the runtime's own routines use it (`yev_ft_decimal` answers its
            // point in it), so a call between them would clobber the value. The instructions
            // allowed here are the ones whose arms move data and branch nowhere: a constant, a
            // parameter copy, a copy, a phi (which emits nothing), a `not` and a binary operation.
            let between = &block.insts[position + 1..use_position];
            if !between.iter().all(|inst| {
                matches!(
                    inst,
                    Inst::Const { .. }
                        | Inst::Param { .. }
                        | Inst::Copy { .. }
                        | Inst::Phi { .. }
                        | Inst::Not { .. }
                        | Inst::Bin { .. }
                )
            }) {
                continue;
            }
            if !reads_from_register(&block.insts[use_position]) {
                continue;
            }
            chosen.insert(dst.0);
            busy_until = Some(use_position);
        }
    }
    chosen
}

/// Whether the arm for this instruction reads a value from where the allocator put it: these are the
/// arms that ask [`Layout::read`] instead of naming the value's slot.
fn reads_from_register(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::Print { .. }
            | Inst::Bin { .. }
            | Inst::Not { .. }
            | Inst::Call { .. }
            | Inst::Join { .. }
            | Inst::Open { .. }
            | Inst::ReadText { .. }
            | Inst::WriteText { .. }
    )
}

/// One instruction.
fn emit_inst(
    out: &mut String,
    module: &Module,
    function: &Function,
    types: &[Type],
    layout: &Layout,
    inst: &Inst,
    done: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    // The one call this function makes reads its number from the target's description like the
    // runtime's own. The name is not `close`: this function binds the `Release` form's own `close`
    // flag, and a format string's implicit capture would take that one and write `$true` where the
    // number belongs - which is what happened once, and what the byte-for-byte diff caught.
    let close_number = X86_64_LINUX.number(Call::Close);
    let name = label(&function.name);
    match inst {
        Inst::Const { dst, value } => match value {
            // A value the allocator keeps in `%r11` is written there once: the move through `%rax`
            // and the store to its slot are the two instructions this saves (part 16 §16.3).
            Constant::Int(number) => match layout.register(*dst) {
                Some(register) => {
                    out.push_str(&format!("    mov ${number}, {register}\n"));
                }
                None => {
                    out.push_str(&format!(
                        "    mov ${number}, %rax\n    mov %rax, {}\n",
                        layout.slot(*dst)
                    ));
                }
            },
            Constant::Bool(answer) => match layout.register(*dst) {
                Some(register) => {
                    out.push_str(&format!("    mov ${}, {register}\n", i32::from(*answer)));
                }
                None => {
                    out.push_str(&format!(
                        "    mov ${}, %rax\n    mov %rax, {}\n",
                        i32::from(*answer),
                        layout.slot(*dst)
                    ));
                }
            },
            Constant::Unit => match layout.register(*dst) {
                Some(register) => {
                    out.push_str(&format!("    movq $0, {register}\n"));
                }
                None => {
                    out.push_str(&format!("    movq $0, {}\n", layout.slot(*dst)));
                }
            },
            Constant::Float(number) => {
                // A `Float64` is the bits of the double in one slot: the machine's own value, so the
                // constant is the number the interpreter holds rather than a decimal that reads as
                // it (part 07 §7.1).
                match layout.register(*dst) {
                    Some(register) => {
                        out.push_str(&format!("    movabs ${}, {register}\n", number.to_bits()));
                    }
                    None => {
                        out.push_str(&format!(
                            "    movabs ${}, %rax\n    mov %rax, {}\n",
                            number.to_bits(),
                            layout.slot(*dst)
                        ));
                    }
                }
            }
            Constant::Str(_) => {
                // The bytes live in `.rodata` with their length in front of them, and the value is a
                // handle to them: nothing is allocated, and the text a program writes is the same
                // text every run (part 07 §7.3).
                let index = text_index(function, *dst);
                match layout.register(*dst) {
                    Some(register) => {
                        out.push_str(&format!(
                            "    lea {}+16(%rip), {register}\n",
                            text_label(&label(&function.name), index)
                        ));
                    }
                    None => {
                        out.push_str(&format!(
                            "    lea {}+16(%rip), %rax\n    mov %rax, {}\n",
                            text_label(&label(&function.name), index),
                            layout.slot(*dst)
                        ));
                    }
                }
            }
        },
        Inst::Param { dst, index } => {
            // A parameter takes the slots its type needs, and the caller pushed them in order, so the
            // value arrives as one run of slots at the position the arguments before it ended at
            // (part 16 §16.5).
            let offset: usize = function.params[..*index]
                .iter()
                .map(|earlier| slots_of(module, earlier))
                .sum();
            let size = slots_of(module, &function.params[*index]);
            for slot in 0..size {
                out.push_str(&format!(
                    "    mov {}(%rbp), %rax\n    mov %rax, {}\n",
                    16 + 8 * (offset + slot),
                    if slot == 0 {
                        layout.slot(*dst)
                    } else {
                        layout.field(*dst, slot - 1)
                    }
                ));
            }
        }
        Inst::Copy { dst, value } => {
            // A copy takes every slot the value has, so a value wider than one slot arrives whole
            // (part 16 §16.5).
            let size = slots_of(module, &types[value.0 as usize]);
            for slot in 0..size {
                let from = if slot == 0 {
                    layout.slot(*value)
                } else {
                    layout.field(*value, slot - 1)
                };
                let to = if slot == 0 {
                    layout.slot(*dst)
                } else {
                    layout.field(*dst, slot - 1)
                };
                out.push_str(&format!("    mov {from}, %rax\n    mov %rax, {to}\n"));
            }
        }
        // The block that enters wrote the value into the slot already.
        Inst::Phi { .. } => {}
        Inst::Not { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    xor $1, %rax\n    mov %rax, {}\n",
                layout.read(*value),
                layout.slot(*dst)
            ));
        }
        Inst::Bin {
            dst,
            op,
            lhs,
            rhs,
            in_place,
        } => emit_bin(out, layout, op, *dst, *lhs, *rhs, types, *in_place)?,
        Inst::Call {
            dst,
            function: callee,
            args,
            line,
            ..
        } => {
            let callee = module
                .functions
                .iter()
                .find(|other| &other.name == callee)
                .expect("validated: a call names a function the module declares");
            // The caller pushes the arguments in reverse, so the first one is nearest the return
            // address, and cleans them up when the call answers. That is this stage's convention,
            // written here rather than assumed: the target's own ABI arrives with the object format
            // of part 31 §31.5.
            // An argument takes the slots its type needs, and the push order is the reverse of the
            // order they are read in, so the first slot of the first argument is nearest the return
            // address (part 16 §16.5).
            let mut pushed = 0;
            // A result wider than one slot is stored by the callee through a pointer the caller
            // passes: the address of the destination is pushed before the arguments, so it sits at
            // `16 + 8 * <the parameters' slots>`(%rbp) in the callee - past every argument, at a
            // position the callee can compute from its own parameter list. One convention, and a
            // discarded result needs no second path: the lowering gives every call a destination,
            // so there is always somewhere to point.
            let result_slots = slots_of(module, &callee.result);
            if result_slots > 1 {
                out.push_str(&format!(
                    "    lea {}, %rax\n    push %rax\n",
                    layout.slot(*dst)
                ));
                pushed += 1;
            }
            for arg in args.iter().rev() {
                let size = slots_of(module, &types[arg.0 as usize]);
                for slot in (0..size).rev() {
                    let from = if slot == 0 {
                        layout.read(*arg)
                    } else {
                        layout.field(*arg, slot - 1)
                    };
                    out.push_str(&format!("    mov {from}, %rax\n    push %rax\n"));
                    pushed += 1;
                }
            }
            // The frame a report names: the callee, its written name's length, and the line the
            // call is written on, stored where this call enters the depth. A report walks these
            // innermost first, so a run says what the interpreter says with the numbers a module
            // carries and not the program's text (part 12 §12.8, part 16 §16.5).
            let written = crate::link::written_name(&callee.name);
            out.push_str(&format!(
                "    mov yev_depth(%rip), %rax\n    imul $24, %rax\n    lea yev_frames(%rip), %rcx\n    add %rax, %rcx\n    lea yev_function_name_{}(%rip), %rax\n    mov %rax, (%rcx)\n    movq ${}, 8(%rcx)\n    movq ${}, 16(%rcx)\n",
                label(&callee.name),
                written.len(),
                line
            ));
            out.push_str(&format!("    call {}\n", label(&callee.name)));
            if pushed > 0 {
                out.push_str(&format!("    add ${}, %rsp\n", 8 * pushed));
            }
            if result_slots <= 1 {
                out.push_str(&format!("    mov %rax, {}\n", layout.slot(*dst)));
            }
        }
        // A task queued here, not run here: `spawn` answers the identity it was given and the child
        // waits until a `join` drains the queue or the run ends (part 13 §13.4). The queue holds the
        // function's entry and a flag per task, so a task spawned in a loop is as many entries as it
        // ran, in the order they were spawned.
        Inst::Spawn {
            dst,
            function: callee,
            ..
        } => {
            let sites = spawnable(module);
            let site = sites
                .iter()
                .position(|name| name == callee)
                .expect("validated: a spawn names a function the module declares");
            // The queue's tail is the number of tasks this run has started, so the identity a task
            // is given is its position plus one: the program itself is 0 and no task is the root's.
            // What the queue holds is the number of the function to run, so the drain calls it
            // directly: the compiler's own assembler has no indirect call, and a table of addresses
            // would need one.
            out.push_str(&format!(
                "    mov yev_task_tail(%rip), %rax\n    cmp ${TASKS}, %rax\n    jae yev_task_no_room\n    lea yev_task_site(%rip), %rcx\n    mov ${site}, %rdx\n    mov %rdx, (%rcx,%rax,8)\n    add $1, %rax\n    mov %rax, yev_task_tail(%rip)\n    lea yev_task_done(%rip), %rcx\n    xor %rdx, %rdx\n    mov %rdx, (%rcx,%rax,8)\n    lea yev_task_parent(%rip), %rcx\n    mov yev_task(%rip), %rdx\n    mov %rdx, (%rcx,%rax,8)\n    mov %rax, {}\n",
                layout.slot(*dst)
            ));
        }
        // A `join`: run the queue until the task this handle names has finished. With the handle in
        // `%rdi`, 0 meaning "drain everything", which is what the run does before it ends.
        Inst::Join { value } => {
            out.push_str(&format!(
                "    mov {}, %rdi\n    call yev_drain\n",
                layout.read(*value)
            ));
        }
        // A function of the module as a value: one handle to a block the program owns, holding the
        // code to call, the name a report prints and that name's length. The block lives in the same
        // arena a list does, so a function value travels through a slot, a list, a map or an
        // optional like any other handle (part 16 §16.5).
        Inst::Func { dst, name, .. } => {
            let written = crate::link::written_name(name);
            out.push_str(&format!(
                "    mov $32, %rdi\n    call yev_alloc\n    lea {}(%rip), %rcx\n    mov %rcx, (%rax)\n    lea yev_function_name_{}(%rip), %rcx\n    mov %rcx, 8(%rax)\n    movq ${}, 16(%rax)\n    movq $0, 24(%rax)\n    mov %rax, {}\n",
                label(name),
                label(name),
                written.len(),
                layout.slot(*dst)
            ));
        }
        // An anonymous function is the same block with the copies it captured after the count, so a
        // call through the value can push them without knowing which function the block holds: the
        // lifted body takes them as its first parameters (part 16 §16.5).
        Inst::Closure {
            dst,
            name,
            captures,
            ..
        } => {
            let written = crate::link::written_name(name);
            let mut pushed = 0;
            for capture in captures.iter().rev() {
                let size = slots_of(module, &types[capture.0 as usize]);
                for slot in (0..size).rev() {
                    let from = if slot == 0 {
                        layout.slot(*capture)
                    } else {
                        layout.field(*capture, slot - 1)
                    };
                    out.push_str(&format!("    mov {from}, %rax\n    push %rax\n"));
                    pushed += 1;
                }
            }
            out.push_str(&format!(
                "    mov ${}, %rdi\n    call yev_alloc\n    mov %rax, %r11\n",
                8 * (4 + pushed)
            ));
            for position in 0..pushed {
                out.push_str(&format!(
                    "    mov {}(%rsp), %rax\n    mov %rax, {}(%r11)\n",
                    8 * position,
                    8 * (4 + position)
                ));
            }
            if pushed > 0 {
                out.push_str(&format!("    add ${}, %rsp\n", 8 * pushed));
            }
            let _ = written;
            out.push_str(&format!(
                "    lea {}(%rip), %rax\n    mov %rax, (%r11)\n    lea yev_anonymous(%rip), %rax\n    mov %rax, 8(%r11)\n    movq ${}, 16(%r11)\n    movq ${}, 24(%r11)\n    mov %r11, {}\n",
                label(name),
                ANONYMOUS.len(),
                pushed,
                layout.slot(*dst)
            ));
        }
        // A call through a value: the block the value names carries the code and the name, and the
        // line is the one the call is written on, so the frame a report walks names the callee and
        // the line the way a direct call does (part 12 §12.8).
        Inst::CallValue {
            dst,
            callee,
            args,
            line,
            ..
        } => {
            let mut pushed = 0;
            for arg in args.iter().rev() {
                let size = slots_of(module, &types[arg.0 as usize]);
                for slot in (0..size).rev() {
                    let from = if slot == 0 {
                        layout.read(*arg)
                    } else {
                        layout.field(*arg, slot - 1)
                    };
                    out.push_str(&format!("    mov {from}, %rax\n    push %rax\n"));
                    pushed += 1;
                }
            }
            out.push_str(&format!("    mov {}, %r10\n", layout.slot(*callee)));
            out.push_str(
                "    mov 24(%r10), %rdx\n1:\n    test %rdx, %rdx\n    jz 2f\n    dec %rdx\n    pushq 32(%r10,%rdx,8)\n    jmp 1b\n2:\n",
            );
            out.push_str(&format!(
                "    mov yev_depth(%rip), %rax\n    imul $24, %rax\n    lea yev_frames(%rip), %rcx\n    add %rax, %rcx\n    mov 8(%r10), %rax\n    mov %rax, (%rcx)\n    mov 16(%r10), %rax\n    mov %rax, 8(%rcx)\n    movq ${line}, 16(%rcx)\n"
            ));
            out.push_str("    call *(%r10)\n");
            out.push_str(&format!(
                "    mov {}, %r10\n    mov 24(%r10), %rdx\n    lea (%rsp,%rdx,8), %rsp\n",
                layout.slot(*callee)
            ));
            if pushed > 0 {
                out.push_str(&format!("    add ${}, %rsp\n", 8 * pushed));
            }
            let result = slots_of(module, &types[dst.0 as usize]);
            if result > 1 {
                return Err(crate::diagnostic::Diagnostic::new(
                    crate::diagnostic::Phase::Lower,
                    NOT_COMPILED,
                    format!(
                        "a `{}` returned from a call through a value is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
                        types[dst.0 as usize].written(),
                        function.name
                    ),
                    crate::span::Span { start: 0, end: 0 },
                ));
            }
            out.push_str(&format!("    mov %rax, {}\n", layout.slot(*dst)));
        }
        // A conversion between the two numbers this stage has. A fraction converted to a whole
        // number truncates towards zero, and one that does not fit stops the run with the
        // interpreter's sentence rather than answering a value nobody asked for: the range is
        // checked before the conversion, because the machine's own conversion answers a value of
        // its own for one that does not fit (part 07 §7.1).
        Inst::Convert { dst, value, to } => match (&types[value.0 as usize], to) {
            (Type::I64, Type::F64) => {
                out.push_str(&format!(
                    "    cvtsi2sd {}, %xmm0\n    movsd %xmm0, {}\n",
                    layout.slot(*value),
                    layout.slot(*dst)
                ));
            }
            (Type::F64, Type::I64) => {
                out.push_str(&format!(
                    "    movsd {}, %xmm0\n    movsd yev_two63(%rip), %xmm1\n    ucomisd %xmm1, %xmm0\n    jae 1f\n    movsd yev_neg_two63(%rip), %xmm1\n    ucomisd %xmm1, %xmm0\n    jb 1f\n    cvttsd2si %xmm0, %rax\n    jmp 2f\n1:\n    mov {}, %rdi\n    call yev_fault_convert\n2:\n    mov %rax, {}\n",
                    layout.slot(*value),
                    layout.slot(*value),
                    layout.slot(*dst)
                ));
            }
            (from, to) => {
                return Err(crate::diagnostic::Diagnostic::new(
                    crate::diagnostic::Phase::Lower,
                    NOT_COMPILED,
                    format!(
                        "a conversion from `{}` to `{}` is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
                        from.written(),
                        to.written(),
                        function.name
                    ),
                    crate::span::Span { start: 0, end: 0 },
                ));
            }
        },
        Inst::Panic {
            message, assertion, ..
        } => {
            out.push_str(&format!(
                "    mov {}, %rdi\n    lea {}(%rip), %rsi\n    mov ${}, %rdx\n    call yev_panic\n",
                layout.slot(*message),
                if *assertion {
                    "yev_assert_head"
                } else {
                    "yev_panic_head"
                },
                panic_head(*assertion).len()
            ));
        }
        Inst::Print { values } => {
            for (position, value) in values.iter().enumerate() {
                if position > 0 {
                    out.push_str("    mov $32, %rdi\n    call yev_print_space\n");
                }
                match &types[value.0 as usize] {
                    Type::I64 => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_i64\n",
                            layout.read(*value)
                        ));
                    }
                    Type::Bool => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_bool\n",
                            layout.read(*value)
                        ));
                    }
                    Type::F64 => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_float\n",
                            layout.read(*value)
                        ));
                    }
                    Type::String => {
                        // The handle points at the bytes, and the eight bytes before them are the
                        // length.
                        out.push_str(&format!(
                            "    mov {}, %rsi\n    mov -8(%rsi), %rdx\n    mov $1, %rdi\n    call yev_write\n",
                            layout.read(*value)
                        ));
                    }
                    // A list of `Int64` prints as `[1, 2, 3]`, the form the interpreter writes
                    // and the form the language writes a list literal in (part 16 §16.5). The
                    // routine walks the run: the length is its first slot and the elements are the
                    // slots after it.
                    Type::List(element) if **element == Type::I64 => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_i64_list\n",
                            layout.read(*value)
                        ));
                    }
                    other => {
                        return Err(crate::diagnostic::Diagnostic::new(
                            crate::diagnostic::Phase::Lower,
                            NOT_COMPILED,
                            format!(
                                "`print` of a `{}` is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
                                other.written(),
                                function.name
                            ),
                            crate::span::Span { start: 0, end: 0 },
                        ))
                    }
                }
            }
            out.push_str("    call yev_print_newline\n");
        }
        Inst::Case {
            dst,
            enumeration,
            case,
            fields,
        } => {
            // A case is its tag in the value's first slot and its fields in the slots after it, so a
            // match reads the tag and a field is one load (part 16 §16.5).
            let tag = module
                .enums
                .iter()
                .find(|other| &other.name == enumeration)
                .and_then(|other| other.cases.iter().position(|(named, _)| named == case))
                .ok_or_else(|| {
                    refuse(
                        &Inst::Case {
                            dst: *dst,
                            enumeration: enumeration.clone(),
                            case: case.clone(),
                            fields: fields.clone(),
                        },
                        function,
                    )
                })?;
            out.push_str(&format!(
                "    mov ${tag}, %rax\n    mov %rax, {}\n",
                layout.slot(*dst)
            ));
            // A field takes the slots its type needs, so a case that carries a struct carries all of
            // it (part 16 §16.5).
            let mut offset = 0;
            for field in fields {
                let size = slots_of(module, &types[field.0 as usize]);
                for slot in 0..size {
                    let from = if slot == 0 {
                        layout.slot(*field)
                    } else {
                        layout.field(*field, slot - 1)
                    };
                    out.push_str(&format!(
                        "    mov {from}, %rax\n    mov %rax, {}\n",
                        layout.field(*dst, offset + slot)
                    ));
                }
                offset += size;
            }
        }
        Inst::IsCase { dst, value, case } => {
            let enumeration = match &types[value.0 as usize] {
                Type::Enum(name) => name.clone(),
                other => {
                    return Err(crate::diagnostic::Diagnostic::new(
                        crate::diagnostic::Phase::Lower,
                        NOT_COMPILED,
                        format!(
                            "a case test of a `{}` is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
                            other.written(),
                            function.name
                        ),
                        crate::span::Span { start: 0, end: 0 },
                    ))
                }
            };
            let tag = module
                .enums
                .iter()
                .find(|other| other.name == enumeration)
                .and_then(|other| other.cases.iter().position(|(named, _)| named == case))
                .unwrap_or(0);
            out.push_str(&format!(
                "    mov {}, %rax\n    cmp ${tag}, %rax\n    sete %al\n    movzbq %al, %rax\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::CaseField {
            dst,
            value,
            case,
            index,
        } => {
            // Where a field sits depends on the widths of the fields declared before it in that case,
            // so the case's declaration is what says where it is (part 16 §16.5).
            let Type::Enum(name) = types[value.0 as usize].clone() else {
                return Err(refuse(
                    &Inst::CaseField {
                        dst: *dst,
                        value: *value,
                        case: case.clone(),
                        index: *index,
                    },
                    function,
                ));
            };
            let fields = module
                .enums
                .iter()
                .find(|other| other.name == name)
                .and_then(|other| other.cases.iter().find(|(named, _)| named == case))
                .map(|(_, fields)| fields.clone())
                .unwrap_or_default();
            let offset: usize = fields[..*index]
                .iter()
                .map(|field| slots_of(module, field))
                .sum();
            let size = fields
                .get(*index)
                .map(|field| slots_of(module, field))
                .unwrap_or(1);
            for slot in 0..size {
                let to = if slot == 0 {
                    layout.slot(*dst)
                } else {
                    layout.field(*dst, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {}, %rax\n    mov %rax, {to}\n",
                    layout.field(*value, offset + slot)
                ));
            }
        }
        Inst::List { dst, ty, values } => {
            // A list is one handle to a run of slots this program owns: its length first, then the
            // values, each taking the slots its type needs (part 16 §16.5).
            let Type::List(element) = ty else {
                return Err(refuse(
                    &Inst::List {
                        dst: *dst,
                        ty: ty.clone(),
                        values: values.clone(),
                    },
                    function,
                ));
            };
            let size = slots_of(module, element);
            // Two words are reserved in front of the length: the capacity sits at `-16` from the
            // handle, and `-8` is reserved and written by nothing, so every reader of a list - the
            // length at `(%ptr)` and the elements at `8(%ptr)` - reads what it always read, and a
            // text value's length at `-8` stays a text value's alone (part 16 §16.5).
            // An empty list literal is given room for four elements: `words` in the bootstrap walk
            // builds one per call and pushes once, and a literal with no room made every one of
            // those pushes copy - 6,700,841 copies asking for 371 MiB on a 26-function window.
            let reserved = if values.is_empty() { 4 } else { values.len() };
            let bytes = 8 * (3 + size * reserved);
            out.push_str(&format!(
                "    mov ${bytes}, %rdi\n    call yev_alloc\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    movq ${}, (%rax)\n",
                layout.slot(*dst),
                values.len()
            ));
            let mut offset = 1;
            for value in values {
                for slot in 0..size {
                    let from = if slot == 0 {
                        layout.slot(*value)
                    } else {
                        layout.field(*value, slot - 1)
                    };
                    out.push_str(&format!(
                        "    mov {from}, %rcx\n    mov {}, %rax\n    mov %rcx, {}(%rax)\n",
                        layout.slot(*dst),
                        8 * (offset + slot)
                    ));
                }
                offset += size;
            }
        }
        Inst::At { dst, value, index } => {
            let Type::List(element) = &types[value.0 as usize] else {
                return Err(refuse(
                    &Inst::At {
                        dst: *dst,
                        value: *value,
                        index: *index,
                    },
                    function,
                ));
            };
            let size = slots_of(module, element);
            // The length is the first slot, so a position is inside the list when it is below it,
            // read unsigned: a negative position is not below anything (part 16 §16.5).
            out.push_str(&format!(
                "    mov {}, %rax\n    mov {}, %rcx\n    mov (%rcx), %rdx\n    cmp %rdx, %rax\n    jae 1f\n    imul ${}, %rax\n    lea 8(%rcx,%rax), %rax\n",
                layout.slot(*index),
                layout.slot(*value),
                8 * size
            ));
            for slot in 0..size {
                out.push_str(&format!(
                    "    mov {}(%rax), %rcx\n    mov %rcx, {}\n",
                    8 * slot,
                    if slot == 0 {
                        layout.slot(*dst)
                    } else {
                        layout.field(*dst, slot - 1)
                    }
                ));
            }
            out.push_str(&format!(
                "    jmp 2f\n1:\n    mov %rdx, %rdi\n    mov {}, %rsi\n    call yev_fault_at\n2:\n",
                layout.slot(*index)
            ));
        }
        Inst::Subsequence {
            dst,
            ty,
            list,
            from,
            to,
        } => {
            let Type::List(element) = ty else {
                return Err(refuse(
                    &Inst::Subsequence {
                        dst: *dst,
                        ty: ty.clone(),
                        list: *list,
                        from: *from,
                        to: *to,
                    },
                    function,
                ));
            };
            let size = slots_of(module, element);
            let stride = 8 * size;
            // The range has to be inside the list: `from` cannot come after `to`, and `to` cannot
            // come after the length. Both are read unsigned, so a negative bound is not inside
            // anything, and a run that asks for a range the list does not have stops in the
            // interpreter's words rather than copying something else (part 16 §16.5).
            out.push_str(&format!(
                "    mov {}, %rcx\n    mov (%rcx), %r8\n    mov {}, %r9\n    mov {}, %r10\n    cmp %r10, %r9\n    ja 1f\n    cmp %r8, %r10\n    ja 1f\n    mov %r10, %rax\n    sub %r9, %rax\n    imul ${stride}, %rax\n    lea 24(%rax), %rdi\n    call yev_alloc\n    mov %r10, %rcx\n    sub %r9, %rcx\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    mov %rcx, (%rax)\n    mov {}, %rsi\n    mov %r9, %rdi\n    imul ${stride}, %rdi\n    add $8, %rdi\n    mov %rcx, %rdx\n    imul ${stride}, %rdx\n    xor %r11, %r11\n2:\n    cmp %rdx, %r11\n    jae 3f\n    mov (%rsi,%rdi,1), %rbx\n    mov %rbx, 8(%rax,%r11,1)\n    add $8, %rdi\n    add $8, %r11\n    jmp 2b\n3:\n    jmp 4f\n1:\n    mov %r8, %rdi\n    mov %r9, %rsi\n    mov %r10, %rdx\n    call yev_fault_subsequence\n4:\n",
                layout.slot(*list),
                layout.slot(*from),
                layout.slot(*to),
                layout.slot(*dst),
                layout.slot(*list)
            ));
        }
        Inst::Set { dst, ty, values } => {
            let Type::Set(element) = ty else {
                return Err(refuse(
                    &Inst::Set {
                        dst: *dst,
                        ty: ty.clone(),
                        values: values.clone(),
                    },
                    function,
                ));
            };
            let Some(kind) = key_kind(element) else {
                return Err(refuse(
                    &Inst::Set {
                        dst: *dst,
                        ty: ty.clone(),
                        values: values.clone(),
                    },
                    function,
                ));
            };
            let size = slots_of(module, element);
            // A set is a map whose values take no slots: the same run, the same scan, and a value
            // written twice keeping the place it was first written in (part 10 §10.3).
            out.push_str(&format!(
                "    mov ${}, %rdi\n    call yev_alloc\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    movq $0, (%rax)\n",
                (3 + values.len() * size) * 8,
                layout.slot(*dst)
            ));
            for value in values {
                out.push_str(&format!(
                    "    mov {}, %rdi\n    lea {}, %rsi\n    mov ${size}, %rdx\n    xor %rcx, %rcx\n    mov ${kind}, %r8\n    lea {}, %r9\n    call yev_map_insert\n",
                    layout.slot(*dst),
                    layout.slot(*value),
                    layout.slot(*value)
                ));
            }
        }
        Inst::SetHas { dst, set, value } => {
            let Type::Set(element) = types[set.0 as usize].clone() else {
                unreachable!("the lowering only asks a set whether it holds a value")
            };
            let Some(kind) = key_kind(&element) else {
                return Err(refuse(
                    &Inst::SetHas {
                        dst: *dst,
                        set: *set,
                        value: *value,
                    },
                    function,
                ));
            };
            out.push_str(&format!(
                "    mov {}, %rdi\n    lea {}, %rsi\n    mov ${}, %rdx\n    xor %rcx, %rcx\n    mov ${kind}, %r8\n    call yev_map_find\n    cmp $-1, %rax\n    setne %al\n    movzbq %al, %rax\n    mov %rax, {}\n",
                layout.slot(*set),
                layout.slot(*value),
                slots_of(module, &element),
                layout.slot(*dst)
            ));
        }
        Inst::SetValues { dst, set } => {
            let Type::Set(element) = types[set.0 as usize].clone() else {
                unreachable!("the lowering only reads the values of a set")
            };
            let size = slots_of(module, &element);
            // A set's values are the run itself, so the list is a copy of it, in the order the
            // values were first written (part 10 §10.3).
            out.push_str(&format!(
                "    mov {}, %rsi\n    mov (%rsi), %rcx\n    mov %rcx, %rdx\n    imul ${}, %rdx\n    lea 24(%rdx), %rdi\n    call yev_alloc\n    mov {}, %rsi\n    mov (%rsi), %rcx\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    mov %rcx, (%rax)\n    xor %rdx, %rdx\n1:\n    cmp %rcx, %rdx\n    jae 2f\n    mov %rdx, %r8\n    imul ${}, %r8\n",
                layout.slot(*set),
                8 * size,
                layout.slot(*set),
                layout.slot(*dst),
                8 * size
            ));
            for slot in 0..size {
                out.push_str(&format!(
                    "    mov {}(%rsi,%r8), %r11\n    mov %r11, {}(%rax,%r8)\n",
                    8 + 8 * slot,
                    8 + 8 * slot
                ));
            }
            out.push_str("    add $1, %rdx\n    jmp 1b\n2:\n");
        }
        Inst::Map {
            dst,
            ty,
            keys,
            values,
        } => {
            let Type::Map(key, value) = ty else {
                return Err(refuse(
                    &Inst::Map {
                        dst: *dst,
                        ty: ty.clone(),
                        keys: keys.clone(),
                        values: values.clone(),
                    },
                    function,
                ));
            };
            let Some(kind) = key_kind(key) else {
                return Err(refuse(
                    &Inst::Map {
                        dst: *dst,
                        ty: ty.clone(),
                        keys: keys.clone(),
                        values: values.clone(),
                    },
                    function,
                ));
            };
            let sk = slots_of(module, key);
            let sv = slots_of(module, value);
            // A map is one handle to a run of slots in the same arena a list uses: its entry count
            // first, then each entry as its key and its value, in the order the keys were first
            // written. A key written twice keeps its place and takes the last value, so the run is
            // as long as the number of pairs written (part 10 §10.3, part 16 §16.5).
            out.push_str(&format!(
                "    mov ${}, %rdi\n    call yev_alloc\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    movq $0, (%rax)\n",
                (3 + keys.len() * (sk + sv)) * 8,
                layout.slot(*dst)
            ));
            for (key_value, value_value) in keys.iter().zip(values.iter()) {
                out.push_str(&format!(
                    "    mov {}, %rdi\n    lea {}, %rsi\n    mov ${sk}, %rdx\n    mov ${sv}, %rcx\n    mov ${kind}, %r8\n    lea {}, %r9\n    call yev_map_insert\n",
                    layout.slot(*dst),
                    layout.slot(*key_value),
                    layout.slot(*value_value)
                ));
            }
        }
        Inst::MapHas { dst, map, key } => {
            let Type::Map(key_ty, value_ty) = types[map.0 as usize].clone() else {
                unreachable!("the lowering only asks a map whether it holds a key")
            };
            let Some(kind) = key_kind(&key_ty) else {
                return Err(refuse(
                    &Inst::MapHas {
                        dst: *dst,
                        map: *map,
                        key: *key,
                    },
                    function,
                ));
            };
            out.push_str(&format!(
                "    mov {}, %rdi\n    lea {}, %rsi\n    mov ${}, %rdx\n    mov ${}, %rcx\n    mov ${kind}, %r8\n    call yev_map_find\n    cmp $-1, %rax\n    setne %al\n    movzbq %al, %rax\n    mov %rax, {}\n",
                layout.slot(*map),
                layout.slot(*key),
                slots_of(module, &key_ty),
                slots_of(module, &value_ty),
                layout.slot(*dst)
            ));
        }
        Inst::MapGet { dst, ty, map, key } => {
            let Type::Optional(_) = ty else {
                return Err(refuse(
                    &Inst::MapGet {
                        dst: *dst,
                        ty: ty.clone(),
                        map: *map,
                        key: *key,
                    },
                    function,
                ));
            };
            let Type::Map(key_ty, value_ty) = types[map.0 as usize].clone() else {
                unreachable!("the lowering only reads a value from a map")
            };
            let Some(kind) = key_kind(&key_ty) else {
                return Err(refuse(
                    &Inst::MapGet {
                        dst: *dst,
                        ty: ty.clone(),
                        map: *map,
                        key: *key,
                    },
                    function,
                ));
            };
            let sk = slots_of(module, &key_ty);
            let sv = slots_of(module, &value_ty);
            // The answer is an optional: the tag says whether the map holds the key, and the value
            // follows it. Nothing is copied from a map that does not hold the key (part 10 §10.3).
            out.push_str(&format!(
                "    mov {}, %rdi\n    lea {}, %rsi\n    mov ${sk}, %rdx\n    mov ${sv}, %rcx\n    mov ${kind}, %r8\n    call yev_map_find\n    cmp $-1, %rax\n    je 1f\n    movq $1, {}\n    mov {}, %rcx\n    mov %rax, %rdx\n    imul ${}, %rdx\n    lea {}(%rcx,%rdx,8), %rsi\n",
                layout.slot(*map),
                layout.slot(*key),
                layout.slot(*dst),
                layout.slot(*map),
                sk + sv,
                8 + 8 * sk
            ));
            for slot in 0..sv {
                out.push_str(&format!(
                    "    mov {}(%rsi), %rax\n    mov %rax, {}\n",
                    8 * slot,
                    layout.field(*dst, slot)
                ));
            }
            out.push_str(&format!(
                "    jmp 2f\n1:\n    movq $0, {}\n",
                layout.slot(*dst)
            ));
            for slot in 0..sv {
                out.push_str(&format!("    movq $0, {}\n", layout.field(*dst, slot)));
            }
            out.push_str("2:\n");
        }
        Inst::MapKeys { dst, map } | Inst::MapValues { dst, map } => {
            let Type::Map(key_ty, value_ty) = types[map.0 as usize].clone() else {
                unreachable!("the lowering only reads the keys or the values of a map")
            };
            let keys = matches!(inst, Inst::MapKeys { .. });
            let (element, from, stride) = if keys {
                (
                    &key_ty,
                    0,
                    slots_of(module, &key_ty) + slots_of(module, &value_ty),
                )
            } else {
                (
                    &value_ty,
                    slots_of(module, &key_ty),
                    slots_of(module, &key_ty) + slots_of(module, &value_ty),
                )
            };
            let size = slots_of(module, element);
            // A list of the keys or of the values, in the order the keys were first written: the run
            // it comes from is walked by its entries, and each entry's key or value is copied whole
            // (part 10 §10.3).
            out.push_str(&format!(
                "    mov {}, %rsi\n    mov (%rsi), %rax\n    imul ${}, %rax\n    lea 24(%rax), %rdi\n    call yev_alloc\n    mov {}, %rsi\n    mov (%rsi), %rcx\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    mov %rcx, (%rax)\n    xor %rdx, %rdx\n1:\n    cmp %rcx, %rdx\n    jae 2f\n    mov %rdx, %r8\n    imul ${}, %r8\n    mov %rdx, %r9\n    imul ${}, %r9\n",
                layout.slot(*map),
                8 * size,
                layout.slot(*map),
                layout.slot(*dst),
                8 * stride,
                8 * size
            ));
            for slot in 0..size {
                // The count is the first slot of both runs, so the first entry's key or value is
                // eight bytes past the handle (part 10 §10.3).
                out.push_str(&format!(
                    "    mov {}(%rsi,%r8), %r11\n    mov %r11, {}(%rax,%r9)\n",
                    8 + 8 * (from + slot),
                    8 + 8 * slot
                ));
            }
            out.push_str("    inc %rdx\n    jmp 1b\n2:\n");
        }
        Inst::Append {
            dst,
            value,
            element,
            in_place,
        } => {
            let Type::List(item) = &types[value.0 as usize] else {
                return Err(refuse(
                    &Inst::Append {
                        dst: *dst,
                        value: *value,
                        element: *element,
                        in_place: false,
                    },
                    function,
                ));
            };
            let size = slots_of(module, item);
            let stride = 8 * size;
            // `push` answers a new list rather than writing into the one it was given, because a
            // list is a value: the values are copied into a run one element longer, and the run the
            // operand names is untouched (part 16 §16.5). This is the path taken whenever the list
            // cannot be grown where it is.
            let mut copy_path: String = format!(
                "    {count}mov {}, %rcx\n    mov (%rcx), %rdx\n    mov %rcx, %r9\n    mov %rdx, %r8\n    lea 1(%r8,%r8), %r11\n    cmp $4, %r11\n    jae 6f\n    mov $4, %r11\n6:\n    mov %r11, %rax\n    imul ${stride}, %rax\n    lea 24(%rax), %rdi\n    call yev_alloc\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %rax, {}\n    lea 1(%r8), %rcx\n    mov %rcx, (%rax)\n",
                layout.slot(*value),
                layout.slot(*dst),
                count = if count_pushes() {
                    COUNT_PUSH_COPY
                } else {
                    ""
                }
            );
            copy_path.push_str(&format!(
                "    mov %r8, %rcx\n    imul ${stride}, %rcx\n    xor %rsi, %rsi\n1:\n    cmp %rcx, %rsi\n    jae 2f\n    mov 8(%r9,%rsi), %rdi\n    mov %rdi, 8(%rax,%rsi)\n    add $8, %rsi\n    jmp 1b\n2:\n    mov %r8, %rdx\n    imul ${stride}, %rdx\n    add $8, %rdx\n"
            ));
            for slot in 0..size {
                let from = if slot == 0 {
                    layout.slot(*element)
                } else {
                    layout.field(*element, slot - 1)
                };
                copy_path.push_str(&format!(
                    "    mov {from}, %rdi\n    mov %rdi, {}(%rax,%rdx)\n",
                    8 * slot
                ));
            }
            if !*in_place {
                out.push_str(&copy_path);
            } else {
                // The list is the push's alone (`compiler/src/unique.rs`), so growing it where it
                // is cannot change a value the program can still read - and the block is grown in
                // place only when it ends exactly where the arena's next allocation starts, which
                // is what stops the growth from overwriting anything else. The two conditions
                // answer different questions: the analysis says the growth is unobservable, this
                // check says it is possible, and a list that fails the check takes the copying
                // path, which is always correct.
                out.push_str(&format!(
                    "    {count}mov {}, %r9\n    mov (%r9), %r8\n    mov -16(%r9), %rdx\n    mov %r8, %rax\n    imul ${stride}, %rax\n    lea 8(%r9,%rax), %rcx\n    lea {stride}(%rcx), %rsi\n    cmp %rdx, %rsi\n    ja 7f\n    inc %r8\n    mov %r8, (%r9)\n",
                    layout.slot(*value),
                    count = if count_pushes() {
                        COUNT_PUSH_IN_PLACE
                    } else {
                        ""
                    }
                ));
                for slot in 0..size {
                    let from = if slot == 0 {
                        layout.slot(*element)
                    } else {
                        layout.field(*element, slot - 1)
                    };
                    out.push_str(&format!(
                        "    mov {from}, %rdi\n    mov %rdi, {}(%rcx)\n",
                        8 * slot
                    ));
                }
                out.push_str(&format!(
                    "    mov %r9, {}\n    jmp 8f\n7:\n",
                    layout.slot(*dst)
                ));
                if count_pushes() {
                    out.push_str(COUNT_PUSH_UNIQUE_COPY);
                }
                out.push_str(&copy_path);
                out.push_str("8:\n");
            }
        }
        Inst::Length { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    mov (%rax), %rax\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::TextByte {
            dst,
            text,
            position,
        } => {
            // A byte of a text is read after the position is checked against the length: a
            // position the text does not have stops the run with the interpreter's sentence, so a
            // stop reads the same on either path (part 16 §16.5). The comparison is unsigned, so a
            // negative position is outside the text too.
            out.push_str(&format!(
                "    mov {}, %rax\n    mov -8(%rax), %rcx\n    mov {}, %rdx\n    cmp %rcx, %rdx\n    jae 1f\n    movzbl (%rax,%rdx), %eax\n    mov %rax, {}\n    jmp 2f\n1:\n    mov %rcx, %rdi\n    mov %rdx, %rsi\n    call yev_fault_text_byte\n2:\n",
                layout.slot(*text),
                layout.slot(*position),
                layout.slot(*dst)
            ));
        }
        Inst::ReadBytes { dst, path } => {
            // The runtime opens the file and answers a run holding its length and then its bytes, or
            // 0 when the file cannot be opened. A list holds a slot for each value, so the bytes are
            // widened into slots here, and the answer is a tag and a handle: `some` of the list, or
            // `none` (part 20 §20.5). The registers are the ones the rest of the emitter keeps its
            // values out of, and %r9 and %r10 carry the run and the count across the allocation.
            let at = format!("{}_{}", label(&function.name), dst.0);
            out.push_str(&format!(
                "    mov {path}, %rdi\n    mov -8(%rdi), %rsi\n    call yev_read_file\n    test %rax, %rax\n    jz {none}\n    mov %rax, %r9\n    mov (%r9), %r10\n    mov %r10, %rdi\n    imul $8, %rdi\n    add $24, %rdi\n    call yev_alloc\n    lea (%rax,%rdi), %r11\n    add $16, %rax\n    mov %r11, -16(%rax)\n    mov %r10, (%rax)\n    xor %rdx, %rdx\n{copy}:\n    cmp %r10, %rdx\n    jae {copied}\n    movzbl 8(%r9,%rdx), %esi\n    mov %rsi, 8(%rax,%rdx,8)\n    inc %rdx\n    jmp {copy}\n{copied}:\n    movq $1, {dst}\n    mov %rax, {field}\n    jmp {done}\n{none}:\n    movq $0, {dst}\n{done}:\n",
                path = layout.slot(*path),
                dst = layout.slot(*dst),
                field = layout.field(*dst, 0),
                copy = format!("read_copy_{at}"),
                copied = format!("read_copied_{at}"),
                none = format!("read_none_{at}"),
                done = format!("read_done_{at}")
            ));
        }
        Inst::Open { dst, path, create } => {
            // The path is a text, and the runtime wants its bytes and its length: the length is the
            // word in front of the bytes, and `create` decides whether the file is made or only
            // opened (part 11 §11.5). A file that cannot be opened stops the run in the runtime,
            // with the interpreter's sentence and code, because whether it is there is not known
            // before the program runs.
            out.push_str(&format!(
                "    mov {path}, %rdi\n    mov -8(%rdi), %rsi\n    mov ${create}, %rdx\n    call yev_open_handle\n    mov %rax, {dst}\n",
                path = layout.read(*path),
                create = i32::from(*create),
                dst = layout.slot(*dst)
            ));
        }
        Inst::ReadText { dst, file } => {
            // What is left in the file, from the handle's position, as a text: the runtime reads
            // into the scratch run and answers a run in the arena with its length in front of its
            // bytes (part 16 §16.5).
            out.push_str(&format!(
                "    mov {file}, %rdi\n    call yev_read_handle\n    mov %rax, {dst}\n",
                file = layout.read(*file),
                dst = layout.slot(*dst)
            ));
        }
        Inst::WriteBytes { file, bytes } => {
            // A list's run is its length and then eight bytes an element, so the routine reads the
            // length from the run's start and the elements from its body.
            out.push_str(&format!(
                "    mov {file}, %rdi\n    call yev_write_check\n    mov {file}, %rdi\n    mov {bytes}, %rsi\n    call yev_write_bytes\n",
                file = layout.read(*file),
                bytes = layout.read(*bytes)
            ));
        }
        Inst::WriteText { file, text } => {
            out.push_str(&format!(
                "    mov {file}, %rdi\n    call yev_write_check\n    mov {file}, %rdi\n    mov {text}, %rsi\n    call yev_write_handle\n",
                file = layout.read(*file),
                text = layout.read(*text)
            ));
        }
        Inst::Release { file, close } => {
            // A handle is a descriptor in its slot, and a released slot is written -1: a stop reads
            // that word to say whether the name still owns the file, and a second release of the
            // same slot closes nothing (part 11 §11.5). The allocator never puts a handle in
            // `%r11`, because a handle is made by a call and a call is what it keeps out of the
            // register; the check says so rather than trusting it.
            if layout.register(*file).is_some() {
                return Err(refuse(inst, function));
            }
            if *close {
                let done = format!("release_{}_{}", label(&function.name), file.0);
                out.push_str(&format!(
                    "    mov {slot}, %rdi\n    test %rdi, %rdi\n    js {done}\n    mov ${close_number}, %rax\n    syscall\n    movq $-1, {slot}\n{done}:\n",
                    slot = layout.slot(*file),
                    done = done
                ));
            } else {
                out.push_str(&format!("    movq $-1, {}\n", layout.slot(*file)));
            }
        }
        Inst::TextSlice {
            dst,
            text,
            from,
            to,
        } => {
            // The bounds are checked against the length first, then each cut against the shape of
            // the bytes, and only then is the answer built: a text's bytes are its own, so a slice
            // is a new run in the arena with the length in front of it (part 16 §16.5). The two
            // stops carry the interpreter's sentences, so a stop reads the same on either path.
            //
            // The registers are the ones `text_byte` uses and no more: %rax for the handle, %rcx
            // for its length, %rdx and %rsi for the two bounds, %r8 as a scratch byte, and %r9 and
            // %r10 across the allocation, which reaches only %rax, %rcx, %rdx and %rdi.
            let at = format!("{}_{}", label(&function.name), dst.0);
            out.push_str(&format!(
                "    mov {text}, %rax\n    mov -8(%rax), %rcx\n    mov {from}, %rdx\n    mov {to}, %rsi\n    test %rdx, %rdx\n    js {fault}\n    cmp %rdx, %rsi\n    jl {fault}\n    cmp %rcx, %rsi\n    jg {fault}\n    test %rdx, %rdx\n    jz {from_ok}\n    cmp %rcx, %rdx\n    je {from_ok}\n    movzbl (%rax,%rdx), %r8d\n    and $192, %r8d\n    cmp $128, %r8d\n    je {cut}\n{from_ok}:\n    cmp %rcx, %rsi\n    je {to_ok}\n    movzbl (%rax,%rsi), %r8d\n    and $192, %r8d\n    cmp $128, %r8d\n    je {cut}\n{to_ok}:\n    lea (%rax,%rdx), %r9\n    mov %rsi, %r10\n    sub %rdx, %r10\n    lea 16(%r10), %rdi\n    call yev_alloc\n    mov %r10, (%rax)\n    mov %r10, 8(%rax)\n    lea 16(%rax), %rdi\n    mov %r9, %rsi\n    mov %r10, %rcx\n{copy}:\n    test %rcx, %rcx\n    jz {done_copy}\n    movzbl (%rsi), %edx\n    mov %dl, (%rdi)\n    inc %rsi\n    inc %rdi\n    dec %rcx\n    jmp {copy}\n{done_copy}:\n    lea 16(%rax), %rcx\n    mov %rcx, {dst}\n    jmp {done}\n{fault}:\n    mov %rsi, %r8\n    mov %rcx, %rdi\n    mov %rdx, %rsi\n    mov %r8, %rdx\n    call yev_fault_text_slice_range\n{cut}:\n    mov %rdx, %rdi\n    call yev_fault_text_slice_cut\n{done}:\n",
                text = layout.slot(*text),
                from = layout.slot(*from),
                to = layout.slot(*to),
                dst = layout.slot(*dst),
                fault = format!("slice_fault_{at}"),
                cut = format!("slice_cut_{at}"),
                from_ok = format!("slice_from_{at}"),
                to_ok = format!("slice_to_{at}"),
                copy = format!("slice_copy_{at}"),
                done_copy = format!("slice_copied_{at}"),
                done = format!("slice_done_{at}")
            ));
        }
        Inst::TextLength { dst, value } => {
            // A text is a handle to bytes the module owns, with its length in the eight bytes in
            // front of them (part 16 §16.5), so its length is one load at a negative offset.
            out.push_str(&format!(
                "    mov {}, %rax\n    mov -8(%rax), %rax\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::IntText { dst, value } => {
            // The digits are the runtime's: it writes them into a run in the arena and answers the
            // text, whose length sits in the eight bytes in front of its bytes (part 16 §16.5).
            out.push_str(&format!(
                "    mov {}, %rdi\n    call yev_int_text\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        // The runtime's parse is not written: `float_parse` needs a correctly rounded conversion
        // from decimal to binary, and the mantissa-over-a-power-of-ten shortcut is wrong on about
        // one decimal string in twelve. It is refused by name rather than answered wrongly, and the
        // refusal is the general one (`YEV5028`) because the condition is the general one - a
        // construct this back end does not emit yet (part 16 §16.3).
        Inst::FloatParse { dst, text } => {
            // An optional is two slots - the tag and then the value - and the runtime answers both,
            // so the tag is the routine's own answer rather than something the back end guesses
            // (part 20 §20.2).
            out.push_str(&format!(
                "    mov {}, %rdi\n    call yev_float_parse\n    mov %rax, {}\n    mov %rdx, {}\n",
                layout.slot(*text),
                layout.slot(*dst),
                layout.field(*dst, 0)
            ));
        }
        Inst::FloatText { dst, value } => {
            // The digits are the runtime's: `yev_float_text` sets the flag the float formatter
            // reads, calls it, and answers the text it built instead of writing it (part 16 §16.5).
            out.push_str(&format!(
                "    mov {}, %rdi\n    call yev_float_text\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::Build { dst, name, fields } => {
            // A struct is its fields in the declaration's order, each taking the slots its type needs,
            // after the value's own slot (part 07 §7.2).
            let definition = module
                .structs
                .iter()
                .find(|other| &other.name == name)
                .ok_or_else(|| {
                    refuse(
                        &Inst::Build {
                            dst: *dst,
                            name: name.clone(),
                            fields: fields.clone(),
                        },
                        function,
                    )
                })?;
            let mut offset = 0;
            for (index, field) in fields.iter().enumerate() {
                let ty = definition
                    .fields
                    .get(index)
                    .map(|(_, ty)| ty.clone())
                    .unwrap_or(Type::Unit);
                let size = slots_of(module, &ty);
                for slot in 0..size {
                    let from = if slot == 0 {
                        layout.slot(*field)
                    } else {
                        layout.field(*field, slot - 1)
                    };
                    out.push_str(&format!(
                        "    mov {from}, %rax\n    mov %rax, {}\n",
                        layout.field(*dst, offset + slot)
                    ));
                }
                offset += size;
            }
        }
        Inst::Field { dst, value, index } => {
            let Type::Struct(name) = types[value.0 as usize].clone() else {
                return Err(refuse(
                    &Inst::Field {
                        dst: *dst,
                        value: *value,
                        index: *index,
                    },
                    function,
                ));
            };
            let Some(definition) = module.structs.iter().find(|other| other.name == name) else {
                return Err(refuse(
                    &Inst::Field {
                        dst: *dst,
                        value: *value,
                        index: *index,
                    },
                    function,
                ));
            };
            let offset: usize = definition.fields[..*index]
                .iter()
                .map(|(_, ty)| slots_of(module, ty))
                .sum();
            let size = definition
                .fields
                .get(*index)
                .map(|(_, ty)| slots_of(module, ty))
                .unwrap_or(1);
            for slot in 0..size {
                let to = if slot == 0 {
                    layout.slot(*dst)
                } else {
                    layout.field(*dst, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {}, %rax\n    mov %rax, {to}\n",
                    layout.field(*value, offset + slot)
                ));
            }
        }
        Inst::Some { dst, value } => {
            out.push_str(&format!(
                "    mov $1, %rax\n    mov %rax, {}\n",
                layout.slot(*dst)
            ));
            let size = slots_of(module, &types[value.0 as usize]);
            for slot in 0..size {
                let from = if slot == 0 {
                    layout.slot(*value)
                } else {
                    layout.field(*value, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {from}, %rax\n    mov %rax, {}\n",
                    layout.field(*dst, slot)
                ));
            }
        }
        Inst::None { dst, .. } => {
            out.push_str(&format!("    movq $0, {}\n", layout.slot(*dst)));
        }
        Inst::IsSome { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    test %rax, %rax\n    setne %al\n    movzbq %al, %rax\n    mov %rax, {}\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::Unwrap { dst, value } => {
            let size = slots_of(module, &types[value.0 as usize]) - 1;
            for slot in 0..size {
                let to = if slot == 0 {
                    layout.slot(*dst)
                } else {
                    layout.field(*dst, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {}, %rax\n    mov %rax, {to}\n",
                    layout.field(*value, slot)
                ));
            }
        }
        Inst::Tuple { dst, values } => {
            // The values in the tuple's own slots, in order and each taking the slots its type needs,
            // so a position read is a load and a tuple crosses a call as one run of slots
            // (part 07 §7.2).
            let mut offset = 0;
            for value in values {
                let size = slots_of(module, &types[value.0 as usize]);
                for slot in 0..size {
                    let from = if slot == 0 {
                        layout.slot(*value)
                    } else {
                        layout.field(*value, slot - 1)
                    };
                    out.push_str(&format!(
                        "    mov {from}, %rax\n    mov %rax, {}\n",
                        layout.field(*dst, offset + slot)
                    ));
                }
                offset += size;
            }
        }
        Inst::Element { dst, value, index } => {
            let Type::Tuple(elements) = types[value.0 as usize].clone() else {
                return Err(refuse(
                    &Inst::Element {
                        dst: *dst,
                        value: *value,
                        index: *index,
                    },
                    function,
                ));
            };
            let offset: usize = elements[..*index]
                .iter()
                .map(|element| slots_of(module, element))
                .sum();
            let size = elements.get(*index).map_or(1, |e| slots_of(module, e));
            for slot in 0..size {
                let to = if slot == 0 {
                    layout.slot(*dst)
                } else {
                    layout.field(*dst, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {}, %rax\n    mov %rax, {to}\n",
                    layout.field(*value, offset + slot)
                ));
            }
        }
        Inst::Range { dst, from, to } => {
            // The two bounds in the value's own slots, so a second walk reads them again rather than
            // consuming them (part 07 §7.2).
            out.push_str(&format!(
                "    mov {}, %rax\n    mov %rax, {}\n    mov {}, %rax\n    mov %rax, {}\n",
                layout.slot(*from),
                layout.field(*dst, 0),
                layout.slot(*to),
                layout.field(*dst, 1)
            ));
        }
        Inst::RangeFrom { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    mov %rax, {}\n",
                layout.field(*value, 0),
                layout.slot(*dst)
            ));
        }
        Inst::RangeTo { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    mov %rax, {}\n",
                layout.field(*value, 1),
                layout.slot(*dst)
            ));
        }
        Inst::Trap { reason } => {
            // A trap is a path the source says the program does not take, so the stop is written where
            // it would be reached and says so in the module's words (part 12 §12.8).
            let index = trap_index(function, reason);
            let message = trap_message(function, reason);
            out.push_str(&format!(
                "    lea {}(%rip), %rsi\n    mov ${}, %rdx\n    jmp yev_fault\n",
                trap_label(&label(&function.name), index),
                message.len()
            ));
        }
        Inst::Jump { target } => {
            out.push_str(&format!("    jmp {name}_b{}\n", target.0));
        }
        Inst::Branch {
            cond,
            then_block,
            else_block,
        } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    test %rax, %rax\n    jne {name}_b{}\n    jmp {name}_b{}\n",
                layout.slot(*cond),
                then_block.0,
                else_block.0
            ));
        }
        Inst::Return { value } => {
            let slots = value
                .map(|value| slots_of(module, &types[value.0 as usize]))
                .unwrap_or(0);
            match value {
                Some(value) if slots > 1 => {
                    // The caller passed the address of its destination as a hidden first argument,
                    // so it is past every parameter's slots. Each slot of the result is stored
                    // through it, and `%rax` carries nothing.
                    let arguments: usize = function
                        .params
                        .iter()
                        .map(|parameter| slots_of(module, parameter))
                        .sum();
                    out.push_str(&format!("    mov {}(%rbp), %rcx\n", 16 + 8 * arguments));
                    for slot in 0..slots {
                        let from = if slot == 0 {
                            layout.slot(*value)
                        } else {
                            layout.field(*value, slot - 1)
                        };
                        out.push_str(&format!(
                            "    mov {from}, %rax\n    mov %rax, {}(%rcx)\n",
                            8 * slot
                        ));
                    }
                }
                Some(value) => out.push_str(&format!("    mov {}, %rax\n", layout.slot(*value))),
                None => out.push_str("    xor %eax, %eax\n"),
            }
            out.push_str(&format!("    jmp {done}\n"));
        }
    }
    Ok(())
}

/// The sentence a run that recurses past the language's call depth stops with, written once so the
/// interpreter, the x86-64 back end and this arm cannot say three different things about one rule.
pub(crate) fn depth_sentence(function: &str) -> String {
    format!(
        "error[YEV4005]: maximum call depth ({}) reached in `{function}`; is a recursive call \
         missing its base case?\n",
        crate::interp::MAX_CALL_DEPTH
    )
}

/// The loop, if the function has one, that cannot leave: a branch on the constant `true` whose
/// false edge nothing else enters and whose body never returns. A run of such a loop ends only by
/// passing the interpreter's ceiling (part 17 §17.4), which this back end does not reproduce, so it
/// is refused rather than left to run where the interpreter would stop.
///
/// The sentence both back ends refuse an unending loop with, so the two cannot drift apart.
pub(crate) fn unending_sentence(function: &str, reason: &str) -> String {
    format!(
        "a loop that cannot leave on its condition is not compiled to machine code yet: the \
         interpreter stops a run at its ceiling with YEV4042 and this back end does not count \
         statements, so `{function}` is refused rather than left to run where the interpreter \
         would stop ({reason})"
    )
}

pub(crate) fn unending(module: &Module, function: &Function) -> Option<String> {
    let mut constants: std::collections::HashMap<u32, &Constant> = Default::default();
    for block in &function.blocks {
        for inst in &block.insts {
            if let Inst::Const { dst, value } = inst {
                constants.insert(dst.0, value);
            }
        }
    }
    for block in &function.blocks {
        for inst in &block.insts {
            let Inst::Branch {
                cond,
                then_block,
                else_block,
            } = inst
            else {
                continue;
            };
            if !matches!(constants.get(&cond.0), Some(Constant::Bool(true))) {
                continue;
            }
            let body = reachable(function, then_block.0, else_block.0);
            let left_by_a_jump = function
                .blocks
                .iter()
                .filter(|other| other.id.0 != block.id.0)
                .flat_map(|other| other.insts.iter().flat_map(successors))
                .any(|target| target == else_block.0);
            let leaves = body.iter().any(|number| {
                function
                    .blocks
                    .iter()
                    .find(|other| other.id.0 == *number)
                    .map(|other| {
                        other.insts.iter().any(|inst| {
                            matches!(inst, Inst::Return { .. })
                                || stops_at_once(module, &constants, inst)
                        })
                    })
                    .unwrap_or(false)
            });
            if !left_by_a_jump && !leaves {
                return Some(format!("the branch in block {}", block.id.0));
            }
        }
    }
    None
}

/// Whether an instruction stops the run the first time it executes: a trap, a panic, an operation
/// on constants that faults, or a call to a function that calls itself and so reaches the depth
/// limit. A loop that holds one of these does leave, by stopping, so it is not a loop that cannot
/// leave (part 16 §16.5).
fn stops_at_once(
    module: &Module,
    constants: &std::collections::HashMap<u32, &Constant>,
    inst: &Inst,
) -> bool {
    match inst {
        Inst::Trap { .. } | Inst::Panic { .. } => true,
        Inst::Bin { op, lhs, rhs, .. } => {
            let left = constants.get(&lhs.0);
            let right = constants.get(&rhs.0);
            let (Some(Constant::Int(a)), Some(Constant::Int(b))) = (left, right) else {
                return false;
            };
            match op {
                Op::Div | Op::Rem => *b == 0,
                Op::Add => a.checked_add(*b).is_none(),
                Op::Sub => a.checked_sub(*b).is_none(),
                Op::Mul => a.checked_mul(*b).is_none(),
                _ => false,
            }
        }
        Inst::Call {
            function: callee,
            args,
            ..
        } => {
            let Some(called) = module.functions.iter().find(|other| other.name == *callee) else {
                return false;
            };
            // The callee stops at once when it calls itself, and when an operation in it faults on
            // the values this call passes (part 16 §16.5).
            let calls_itself = called.blocks.iter().any(|block| {
                block
                    .insts
                    .iter()
                    .any(|inst| matches!(inst, Inst::Call { function, .. } if *function == *callee))
            });
            if calls_itself {
                return true;
            }
            let mut known: std::collections::HashMap<u32, &Constant> = Default::default();
            for block in &called.blocks {
                for inst in &block.insts {
                    match inst {
                        Inst::Const { dst, value } => {
                            known.insert(dst.0, value);
                        }
                        Inst::Param { dst, index } => {
                            if let Some(value) =
                                args.get(*index).and_then(|arg| constants.get(&arg.0))
                            {
                                known.insert(dst.0, value);
                            }
                        }
                        _ => {}
                    }
                }
            }
            called.blocks.iter().any(|block| {
                block.insts.iter().any(|inst| match inst {
                    Inst::Bin { op, lhs, rhs, .. } => {
                        let (Some(Constant::Int(a)), Some(Constant::Int(b))) =
                            (known.get(&lhs.0), known.get(&rhs.0))
                        else {
                            return false;
                        };
                        match op {
                            Op::Div | Op::Rem => *b == 0,
                            Op::Add => a.checked_add(*b).is_none(),
                            Op::Sub => a.checked_sub(*b).is_none(),
                            Op::Mul => a.checked_mul(*b).is_none(),
                            _ => false,
                        }
                    }
                    _ => false,
                })
            })
        }
        _ => false,
    }
}

/// The blocks a loop's body holds: what its entry reaches without passing through its exit.
fn reachable(function: &Function, entry: u32, exit: u32) -> Vec<u32> {
    let mut seen: Vec<u32> = Vec::new();
    let mut queue: Vec<u32> = vec![entry];
    while let Some(number) = queue.pop() {
        if number == exit || seen.contains(&number) {
            continue;
        }
        seen.push(number);
        if let Some(block) = function.blocks.iter().find(|other| other.id.0 == number) {
            for inst in &block.insts {
                for target in successors(inst) {
                    queue.push(target);
                }
            }
        }
    }
    seen
}

/// The blocks an instruction can go to.
fn successors(inst: &Inst) -> Vec<u32> {
    match inst {
        Inst::Jump { target } => vec![target.0],
        Inst::Branch {
            then_block,
            else_block,
            ..
        } => vec![then_block.0, else_block.0],
        _ => Vec::new(),
    }
}

/// The counter increments a build that counts its pushes writes. `inc` has no memory form in the
/// encoder this toolchain ships (`compiler/src/yma_forms.rs`), so a count is a load, an increment
/// and a store, and the copy path holds `%rax` and the in-place path holds `%rcx` at the sites
/// below - hence the push and the pop, which leave every register as they found it.
const COUNT_PUSH_COPY: &str = "push %rax\n    mov yev_push_copy(%rip), %rax\n    inc %rax\n    mov %rax, yev_push_copy(%rip)\n    pop %rax\n    ";
const COUNT_PUSH_IN_PLACE: &str = "push %rax\n    mov yev_push_in_place(%rip), %rax\n    inc %rax\n    mov %rax, yev_push_in_place(%rip)\n    pop %rax\n    ";
const COUNT_PUSH_UNIQUE_COPY: &str = "    push %rax\n    mov yev_push_unique_copy(%rip), %rax\n    inc %rax\n    mov %rax, yev_push_unique_copy(%rip)\n    pop %rax\n";

/// An arithmetic operation or a comparison, with the fault it can raise.
#[allow(clippy::too_many_arguments)]
fn emit_bin(
    out: &mut String,
    layout: &Layout,
    op: &Op,
    dst: ValueId,
    lhs: ValueId,
    rhs: ValueId,
    types: &[Type],
    in_place: bool,
) -> Result<(), crate::diagnostic::Diagnostic> {
    let ty = &types[lhs.0 as usize];
    if matches!(ty, Type::I64) {
        match op {
            Op::Add | Op::Sub | Op::Mul => {
                let instruction = match op {
                    Op::Add => "add",
                    Op::Sub => "sub",
                    _ => "imul",
                };
                out.push_str(&format!(
                    "    mov {}, %rax\n    {instruction} {}, %rax\n    jo yev_fault_overflow\n    mov %rax, {}\n",
                    layout.read(lhs),
                    layout.read(rhs),
                    layout.slot(dst)
                ));
                return Ok(());
            }
            Op::Div | Op::Rem => {
                // A divisor of zero stops the run for both, and a division whose quotient leaves
                // the range stops it too; the remainder at that edge does not (part 07 §7.1).
                if matches!(op, Op::Div) {
                    out.push_str(&format!(
                        "    mov {}, %rcx\n    test %rcx, %rcx\n    je yev_fault_division\n    \
                         mov {}, %rax\n    cmp $-1, %rcx\n    jne 1f\n    \
                         mov $-9223372036854775808, %rdx\n    cmp %rdx, %rax\n    je yev_fault_overflow\n1:\n    \
                         cqto\n    idiv %rcx\n    mov %rax, {}\n",
                        layout.read(rhs),
                        layout.read(lhs),
                        layout.slot(dst)
                    ));
                } else {
                    // `Int64::MIN % -1` is 0: the quotient would leave the range and the remainder
                    // does not, and the machine traps inside the division itself, so a remainder by
                    // -1 answers 0 without dividing at all (part 07 §7.1).
                    out.push_str(&format!(
                        "    mov {}, %rcx\n    test %rcx, %rcx\n    je yev_fault_remainder\n    \
                         cmp $-1, %rcx\n    je 2f\n    mov {}, %rax\n    cqto\n    idiv %rcx\n    \
                         mov %rdx, %rax\n    jmp 3f\n2:\n    xor %eax, %eax\n3:\n    mov %rax, {}\n",
                        layout.read(rhs),
                        layout.read(lhs),
                        layout.slot(dst)
                    ));
                }
                return Ok(());
            }
            Op::Eq | Op::NotEq | Op::Lt | Op::Le => {}
        }
    }
    if matches!(ty, Type::F64) {
        match op {
            Op::Add | Op::Sub | Op::Mul | Op::Div => {
                let instruction = match op {
                    Op::Add => "addsd",
                    Op::Sub => "subsd",
                    Op::Mul => "mulsd",
                    _ => "divsd",
                };
                // A `Float64` in YEV is a finite double: the type has no infinity and no `NaN` as a
                // value, and a computation that would produce one stops the run (part 07 §7.1). The
                // test below is the exponent all ones with a zero mantissa, which is infinity and not
                // `NaN`: a division by zero is caught before the division, and what is left for this
                // check is a result that left the range, which stops the run with the interpreter's
                // sentence (YEV4017).
                // A divisor of zero stops the run before any infinity is produced, with the
                // division's own code and sentence: a `Float64` in YEV is a finite double, so there
                // is no infinity for the division to answer (part 07 §7.1).
                if matches!(op, Op::Div) {
                    out.push_str(&format!(
                        "    movsd {}, %xmm1\n    xorpd %xmm2, %xmm2\n    ucomisd %xmm2, %xmm1\n    jp 5f\n    je yev_fault_division\n5:\n",
                        layout.read(rhs)
                    ));
                }
                out.push_str(&format!(
                    "    movsd {lhs}, %xmm0\n    {instruction} {rhs}, %xmm0\n    movq %xmm0, %rax\n    mov %rax, %rcx\n    shl $1, %rcx\n    movabs $0xffe0000000000000, %rdx\n    cmp %rdx, %rcx\n    je 1f\n    jmp 2f\n1:\n    test %rax, %rax\n    js 3f\n    lea yev_float_inf(%rip), %rsi\n    mov ${inf}, %rdx\n    jmp 4f\n3:\n    lea yev_float_neg_inf(%rip), %rsi\n    mov ${neg_inf}, %rdx\n4:\n    call yev_fault_float_range\n2:\n    mov %rax, {dst}\n",
                    lhs = layout.read(lhs),
                    rhs = layout.read(rhs),
                    dst = layout.slot(dst),
                    inf = INF.len(),
                    neg_inf = NEG_INF.len()
                ));
                return Ok(());
            }
            Op::Eq | Op::NotEq | Op::Lt | Op::Le => {
                // `>` and `>=` are lowered with the operands swapped, so four conditions are all the
                // module is asked for. A pair that holds a `NaN` is one YEV cannot build today: the
                // type has no `NaN` value, and no operation answers one (part 07 §7.1). The rule is
                // written for the day one can, and the parity flag is what says whether the pair was
                // unordered: joined with `and` where the answer is "no", because such a pair is equal
                // to nothing and below everything, and with `or` where the answer is "yes", because
                // it is different from everything.
                let (instruction, fix) = match op {
                    Op::Eq => ("sete", Some(("setnp", "and"))),
                    Op::NotEq => ("setne", Some(("setp", "or"))),
                    Op::Lt => ("setb", Some(("setnp", "and"))),
                    _ => ("setbe", Some(("setnp", "and"))),
                };
                out.push_str(&format!(
                    "    movsd {}, %xmm0\n    movsd {}, %xmm1\n    ucomisd %xmm1, %xmm0\n    {instruction} %al\n",
                    layout.read(lhs),
                    layout.read(rhs)
                ));
                if let Some((fix, join)) = fix {
                    out.push_str(&format!("    {fix} %cl\n    {join} %cl, %al\n"));
                }
                out.push_str(&format!(
                    "    movzbq %al, %rax\n    mov %rax, {}\n",
                    layout.slot(dst)
                ));
                return Ok(());
            }
            _ => {}
        }
    }
    if matches!(ty, Type::String) {
        if matches!(op, Op::Add) {
            // Joining two texts: a text's bytes are the run behind its handle and its length is the
            // eight bytes in front of them, so the answer is one run in the arena holding both
            // lengths and both runs, and `yev_text_join` writes it. The operands are unchanged and
            // the answer is a new text (part 20 §20.2, YEV-STD-14).
            // The list's in-place path is the template: grow the value where it is when the
            // analysis proved it is this instruction's own and when it ends exactly where the
            // arena's next allocation begins, so the growth cannot overwrite anything. A text has
            // no limit word - its bytes run to its end and the heap is what follows them - so the
            // check is `end == yev_heap`, the list's check with the heap standing in for a block's
            // limit. Anything else falls through to the copying join, which is always correct.
            let routine = if in_place {
                "yev_text_grow"
            } else {
                "yev_text_join"
            };
            out.push_str(&format!(
                "    mov {}, %rdi\n    mov {}, %rsi\n    call {routine}\n    mov %rax, {}\n",
                layout.read(lhs),
                layout.read(rhs),
                layout.slot(dst)
            ));
            return Ok(());
        }
        // Two texts are equal when their bytes are, and each handle names its own length. `+` is
        // answered above and `==` and `!=` here; every other operator on two texts is refused by the
        // checker (`YEV3020`), so there is nothing left on two texts for this back end to refuse,
        // and a refusal written here would be one that can never fire. The reason it is worth
        // saying: answering a `+` as a comparison is what a debug build of `panic` did before this,
        // and it read a text out of `1` and killed the process with a signal instead of a sentence.
        out.push_str(&format!(
            "    mov {}, %rdi\n    mov {}, %rsi\n    call yev_text_equal\n",
            layout.read(lhs),
            layout.read(rhs)
        ));
        if matches!(op, Op::NotEq) {
            out.push_str("    xor $1, %al\n");
        }
        out.push_str(&format!(
            "    movzbq %al, %rax\n    mov %rax, {}\n",
            layout.slot(dst)
        ));
        return Ok(());
    }
    // Two maps are equal when they hold the same entries, whatever order they were built in, and
    // two sets when they hold the same values: each entry of one is looked up in the other, so a
    // map is compared by what it holds and not by where it keeps it (part 07 YEV-TYPE-13, part 10
    // §10.3). A key and a value are compared by kind, and a value of a type this stage cannot
    // compare is refused by name below rather than answered from a slot. A key or a value that has a
    // kind is a number, a `Bool` or a text, and each of those takes one slot, so the slot counts the
    // routine is given are one.
    if matches!(op, Op::Eq | Op::NotEq) {
        if let Type::Map(key, value) = ty {
            if let (Some(key_kind), Some(value_kind)) = (key_kind(key), key_kind(value)) {
                out.push_str(&format!(
                    "    mov {}, %rdi\n    mov {}, %rsi\n    mov $1, %rdx\n    mov $1, %rcx\n    mov ${key_kind}, %r8\n    mov ${value_kind}, %r9\n    call yev_map_equal\n",
                    layout.read(lhs),
                    layout.read(rhs)
                ));
                if matches!(op, Op::NotEq) {
                    out.push_str("    xor $1, %al\n");
                }
                out.push_str(&format!(
                    "    movzbq %al, %rax\n    mov %rax, {}\n",
                    layout.slot(dst)
                ));
                return Ok(());
            }
        }
        if let Type::Set(element) = ty {
            if let Some(kind) = key_kind(element) {
                out.push_str(&format!(
                    "    mov {}, %rdi\n    mov {}, %rsi\n    mov $1, %rdx\n    xor %rcx, %rcx\n    mov ${kind}, %r8\n    mov $3, %r9\n    call yev_map_equal\n",
                    layout.read(lhs),
                    layout.read(rhs)
                ));
                if matches!(op, Op::NotEq) {
                    out.push_str("    xor $1, %al\n");
                }
                out.push_str(&format!(
                    "    movzbq %al, %rax\n    mov %rax, {}\n",
                    layout.slot(dst)
                ));
                return Ok(());
            }
        }
    }
    // A comparison of one slot each is a comparison of the whole value only for a type that is one
    // slot wide and holds its own value. A map, a set, a list, a struct, an enum, a tuple and an
    // optional are more than that, and a text is compared above, so each of those is refused by name
    // rather than answered from the first slot (part 16 §16.5).
    if !matches!(ty, Type::I64 | Type::Bool | Type::F64) {
        return Err(crate::diagnostic::Diagnostic::new(
            crate::diagnostic::Phase::Lower,
            NOT_COMPILED,
            format!(
                "`{}` on a `{}` in a native build is not compiled to machine code yet: a comparison of one slot is not a comparison of that value, so it is refused rather than answered from the first slot",
                op.written(),
                ty.written()
            ),
            crate::span::Span { start: 0, end: 0 },
        ));
    }
    let condition = match op {
        Op::Eq => "e",
        Op::NotEq => "ne",
        Op::Lt => "l",
        Op::Le => "le",
        _ => unreachable!("the arithmetic returned above"),
    };
    out.push_str(&format!(
        "    mov {}, %rax\n    cmp {}, %rax\n    set{condition} %al\n    movzbq %al, %rax\n    mov %rax, {}\n",
        layout.read(lhs),
        layout.read(rhs),
        layout.slot(dst)
    ));
    Ok(())
}

/// The runtime every program links: writing to the two streams, and the stops a run can reach.
///
/// The words are the interpreter's, because a program that stops says the same thing whichever path
/// ran it, and the code is the one the interpreter gives that stop.
/// Give every routine of the runtime the frame description the emitter gives its own functions.
///
/// The runtime is hand-written assembly and it builds frames the same way: `push %rbp`, the move,
/// and the callee-saved registers it keeps across a call. A walker inside `yev_print_i64` or
/// `yev_panic` has to find its caller as surely as one inside a function the program declares, and
/// every print and every stop goes through those two (part 31 §31.2). The routines are the labels
/// at the start of a line in a text section; the data labels in `.rodata` and `.bss` are not code
/// and take no entry. A register the routine saves is described where it is saved, and a temporary
/// it pushes around a call is not: a temporary is not a register a walker restores.
fn with_unwind(runtime: &str) -> String {
    let mut out = String::with_capacity(runtime.len() + runtime.len() / 4);
    let mut in_text = false;
    let mut open = false;
    let mut framed = false;
    // How far the stack pointer stands below the frame pointer, so a saved register's place from
    // the canonical frame address is known.
    let mut below = 0i64;
    // What tells a routine from a jump target inside one: the runtime writes a comment above each
    // routine and nothing above a label it jumps to, so a comment (or a `.globl` naming the label)
    // before a label is what marks a boundary. Without that the transform would cut an FDE at every
    // `yev_pf_...` target and the assembler would drop most of them.
    let mut comment_before = false;
    let mut globl_before: Option<String> = None;
    let mut has_frame = false;
    for line in runtime.lines() {
        let trimmed = line.trim();
        let section = trimmed.starts_with(".section")
            || matches!(trimmed, ".text" | ".data" | ".bss" | ".rodata");
        if section {
            if open {
                out.push_str("    .cfi_endproc\n");
                open = false;
                framed = false;
                below = 0;
            }
            in_text = trimmed == ".text" || trimmed.starts_with(".section .text");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let label = in_text
            && !line.starts_with(' ')
            && trimmed.ends_with(':')
            && trimmed
                .chars()
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
        let routine = label
            && (comment_before || globl_before.as_deref() == Some(trimmed.trim_end_matches(':')));
        let was_globl = trimmed.strip_prefix(".globl ").map(str::to_string);
        if !label && !section {
            comment_before = trimmed.starts_with('#');
            if let Some(name) = &was_globl {
                globl_before = Some(name.clone());
            } else if !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !trimmed.starts_with(".globl")
            {
                globl_before = None;
            }
        }
        if label && !routine {
            out.push_str(line);
            out.push('\n');
            // A label inside a routine is where a jump lands, and a jump lands with the routine's
            // frame intact. The second epilogue of a routine that has two is reached this way: the
            // `ret` of the first put the count back to the state at entry, so the block after it
            // would otherwise be described as `rsp+8` with the caller's frame pointer unsaved,
            // while the machine there still has the frame pointer holding the frame and the
            // caller's frame pointer saved sixteen below it. The label re-declares both.
            if open && !framed && has_frame {
                out.push_str("    .cfi_def_cfa %rbp, 16\n    .cfi_offset %rbp, -16\n");
                framed = true;
                below = 16;
            }
            continue;
        }
        if routine {
            if open {
                out.push_str("    .cfi_endproc\n");
            }
            out.push_str(line);
            out.push_str("\n    .cfi_startproc\n");
            open = true;
            framed = false;
            has_frame = false;
            // The stack pointer starts eight below the canonical frame address, where the return
            // address is: a routine that opens by saving a register saves it at `c-16` and not at
            // `c-8`, and a walker reading `c-8` there would take the next register's slot for it.
            below = 8;
            comment_before = false;
            globl_before = None;
            continue;
        }
        if in_text && open {
            if trimmed == "push %rbp" && !framed {
                out.push_str(line);
                out.push_str("\n    .cfi_def_cfa_offset 16\n    .cfi_offset %rbp, -16\n");
                below = 16;
                has_frame = true;
                continue;
            }
            if trimmed == "mov %rsp, %rbp" && !framed {
                out.push_str(line);
                out.push_str("\n    .cfi_def_cfa %rbp, 16\n");
                framed = true;
                below = 16;
                continue;
            }
            if trimmed == "mov %rbp, %rsp" && !framed {
                // The second epilogue of a routine with two exits starts here, after the `ret` of
                // the first put the count back to the state at entry: the frame pointer still
                // holds the frame, so the address is its again and the caller's frame pointer is
                // saved sixteen below it, the way the opening `push` and `mov` described.
                out.push_str(line);
                out.push_str("\n    .cfi_def_cfa %rbp, 16\n");
                framed = true;
                below = 16;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("push %") {
                out.push_str(line);
                out.push('\n');
                below += 8;
                // A routine without a frame pointer has no frame to describe, but it still moves
                // the stack: the canonical frame address is the stack pointer's, so every push
                // moves it, and a register the routine saves has to be described where it lands.
                if !framed {
                    out.push_str("    .cfi_adjust_cfa_offset 8\n");
                }
                if matches!(rest, "rbx" | "r12" | "r13" | "r14" | "r15" | "rbp") {
                    out.push_str(&format!("    .cfi_offset %{rest}, -{below}\n"));
                }
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("pop %") {
                out.push_str(line);
                out.push('\n');
                if rest == "rbp" && framed {
                    // The frame itself goes: the address is the stack pointer's again and the
                    // caller's frame pointer is no longer saved here, so a sample on the `ret`
                    // unwinds to the caller rather than to the middle of this routine.
                    out.push_str("    .cfi_def_cfa %rsp, 8\n    .cfi_restore %rbp\n");
                    framed = false;
                    below = 8;
                    continue;
                }
                if matches!(rest, "rbx" | "r12" | "r13" | "r14" | "r15") {
                    out.push_str(&format!("    .cfi_restore %{rest}\n"));
                }
                below -= 8;
                if !framed {
                    out.push_str("    .cfi_adjust_cfa_offset -8\n");
                }
                continue;
            }
            if trimmed == "ret" {
                // A routine with two epilogues has two runs of pops, and only one of them runs. The
                // state at a `ret` is the state at entry, so the count restarts here rather than
                // carrying on into the second epilogue and describing a stack below its own start.
                out.push_str(line);
                out.push('\n');
                below = 8;
                framed = false;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("sub $") {
                if let Some(size) = rest.strip_suffix(", %rsp") {
                    out.push_str(line);
                    out.push('\n');
                    let size: i64 = size.parse().unwrap_or(0);
                    below += size;
                    if !framed {
                        out.push_str(&format!("    .cfi_adjust_cfa_offset {size}\n"));
                    }
                    continue;
                }
            }
            if let Some(rest) = trimmed.strip_prefix("add $") {
                if let Some(size) = rest.strip_suffix(", %rsp") {
                    out.push_str(line);
                    out.push('\n');
                    let size: i64 = size.parse().unwrap_or(0);
                    below -= size;
                    if !framed {
                        out.push_str(&format!("    .cfi_adjust_cfa_offset -{size}\n"));
                    }
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    if open {
        out.push_str("    .cfi_endproc\n");
    }
    out
}

/// The functions a task can start, in the order the module writes them, once each.
///
/// The drain calls them by number rather than by address: the compiler's own assembler has no
/// indirect call, so the dispatch is a chain of compares and direct calls written from this list.
pub(crate) fn spawnable(module: &Module) -> Vec<String> {
    let mut sites: Vec<String> = Vec::new();
    for function in &module.functions {
        for block in &function.blocks {
            for inst in &block.insts {
                if let Inst::Spawn {
                    function: started, ..
                } = inst
                {
                    if !sites.iter().any(|name| name == started) {
                        sites.push(started.clone());
                    }
                }
            }
        }
    }
    sites
}

fn runtime(
    module: &Module,
    code_section: &str,
    hooks: &str,
    hook_texts: &str,
    watches: &str,
    watch_words: &str,
) -> String {
    // Every call the runtime makes reads its number from the target's description rather than from
    // a literal, so a target that makes a call another way has one place to say so.
    let read = X86_64_LINUX.number(Call::Read);
    let write = X86_64_LINUX.number(Call::Write);
    let open = X86_64_LINUX.number(Call::Open);
    let close = X86_64_LINUX.number(Call::Close);
    let exit = X86_64_LINUX.number(Call::Exit);
    // The cause of a failed open is chosen by the number the kernel answered with: one comparison
    // and one jump per entry of the table, and each entry's own stub writes its word.
    let mut open_cause_dispatch = String::new();
    for &(number, _) in ERRNO_CAUSES {
        open_cause_dispatch.push_str(&format!(
            "    cmp ${number}, %r12\n    je yev_open_errno_{number}\n"
        ));
    }
    open_cause_dispatch.push_str("    jmp yev_open_unknown_errno\n");
    for &(number, cause) in ERRNO_CAUSES {
        open_cause_dispatch.push_str(&format!(
            "yev_open_errno_{number}:\n    lea yev_errno_{number}(%rip), %rsi\n    mov ${}, %rdx\n    jmp yev_open_errno_cause\n",
            cause.len()
        ));
    }
    let mut out = String::from(
        r#"
    .section .rodata
yev_true:
    .ascii "true"
yev_false:
    .ascii "false"
yev_list_open:
    .ascii "["
yev_list_comma:
    .ascii ", "
yev_list_close:
    .ascii "]"
"#,
    );
    // Every text the program writes, with its length in front of it: a `String` value is a handle
    // to these bytes, eight bytes past the length it names.
    for function in &module.functions {
        let mut index = 0;
        for block in &function.blocks {
            for inst in &block.insts {
                if let Inst::Const {
                    value: Constant::Str(text),
                    ..
                } = inst
                {
                    // Two words in front of the bytes: the capacity and then the length. The
                    // capacity is the length and never more - a literal is in the data section,
                    // where nothing may be written, so an append that believed there was room
                    // would fault somewhere far from the append that caused it.
                    out.push_str(&format!(
                        "{}:\n    .quad {}\n    .quad {}\n",
                        text_label(&label(&function.name), index),
                        text.len(),
                        text.len()
                    ));
                    // The bytes themselves, one by one: a text is any UTF-8, and a literal that
                    // reaches the assembler as a string would need escaping it agrees with.
                    if !text.is_empty() {
                        let bytes: Vec<String> =
                            text.bytes().map(|byte| byte.to_string()).collect();
                        out.push_str(&format!("    .byte {}\n", bytes.join(", ")));
                    }
                    index += 1;
                }
            }
        }
    }
    out.push_str("    .data\nyev_push_in_place:\n    .quad 0\nyev_push_copy:\n    .quad 0\nyev_push_unique_copy:\n    .quad 0\nyev_heap:\n    .quad yev_arena\nyev_text_copies:\n    .quad 0\nyev_text_grows:\n    .quad 0\nyev_ft_stream:\n    .quad 1\nyev_ft_answer:\n    .quad 0\n");
    // The task a frame runs in, and the counter that names the next one: the program itself is 0,
    // the identity no spawn is ever given, and the first task a `spawn` starts is 1 (`docs/ydi.md`).
    out.push_str("yev_task:\n    .quad 0\n");
    out.push_str(&arena_directive());
    // The float formatter's scratch: limbs for the exact expansion, one digit buffer for each of
    // the three decimals it compares, the candidate and its increment, and the text it writes.
    out.push_str("yev_ft_limbs:\n    .space 512\nyev_ft_da:\n    .space 900\nyev_ft_db:\n    .space 900\nyev_ft_dc:\n    .space 900\nyev_ft_out:\n    .space 900\nyev_ft_up:\n    .space 900\nyev_ft_text:\n    .space 900\nyev_ft_low_len:\n    .quad 0\nyev_ft_low_point:\n    .quad 0\nyev_ft_high_len:\n    .quad 0\nyev_ft_high_point:\n    .quad 0\nyev_ft_inclusive:\n    .quad 0\nyev_fp_digits:\n    .space 800\nyev_fp_point:\n    .quad 0\nyev_fp_count:\n    .quad 0\nyev_fp_sign:\n    .quad 0\nyev_fp_zero:\n    .quad 0\nyev_fp_sticky:\n    .quad 0\n");
    out.push_str(&format!("yev_frames:\n    .space {}\n", 24 * FRAMES));
    // The queue of tasks a run has spawned and not finished: its head, its tail, the function to run
    // for each, and whether each has finished. It lives in `.bss` with the rest of the run's
    // storage, because a `.space` in `.data` is bytes in the file and the object writer carries
    // storage only where a section says it is uninitialised (`docs/ydi.md`).
    out.push_str(&format!(
        "yev_task_head:\n    .quad 0\nyev_task_tail:\n    .quad 0\n@@WATCH_WORDS@@\nyev_task_site:\n    .space {}\nyev_task_done:\n    .space {}\nyev_task_parent:\n    .space {}\n",
        8 * (TASKS + 1),
        8 * (TASKS + 1),
        8 * (TASKS + 1)
    ));
    out.push_str("yev_depth:\n    .quad 0\n    .section .rodata\n");
    out.push_str(&format!(
        "yev_memory:\n    .ascii {}\n",
        ascii_literal(MEMORY)
    ));
    // The arena's size as digits: a constant known at compile time, so it is written as text
    // rather than moved into a register. The limit message does not get to widen the instruction
    // vocabulary the assembler has to read.
    out.push_str(&format!(
        "yev_memory_of:\n    .ascii {}\nyev_memory_size:\n    .ascii {}\nyev_memory_asked:\n    .ascii {}\nyev_memory_newline:\n    .byte 10\n",
        ascii_literal(MEMORY_OF),
        ascii_literal(arena_bytes().to_string()),
        ascii_literal(MEMORY_ASKED)
    ));
    out.push_str(&format!(
        "yev_file_size:\n    .ascii {}\n",
        ascii_literal(FILE_SIZE)
    ));
    out.push_str(&format!(
        "yev_no_room:\n    .ascii {}\n",
        ascii_literal(NO_ROOM)
    ));
    out.push_str(&format!(
        "yev_task_no_room_message:\n    .ascii {}\n",
        ascii_literal(TASK_ROOM)
    ));
    out.push_str(&format!(
        "yev_task_room_spawn:\n    .ascii {}\nyev_task_room_close:\n    .ascii {}\n",
        ascii_literal(TASK_ROOM_SPAWN),
        ascii_literal(TASK_ROOM_CLOSE)
    ));
    out.push_str(&format!(
        "yev_task_failed_head:\n    .ascii {}\nyev_task_failed_parent:\n    .ascii {}\nyev_task_failed_program:\n    .ascii {}\nyev_task_failed_close:\n    .ascii {}\n", ascii_literal(TASK_FAILED_HEAD) , ascii_literal(TASK_FAILED_PARENT) , ascii_literal(TASK_FAILED_PROGRAM) , ascii_literal(TASK_FAILED_CLOSE) ));
    out.push_str(&format!(
        "yev_panic_head:\n    .ascii {}\n",
        ascii_literal(panic_head(false))
    ));
    out.push_str(&format!(
        "yev_assert_head:\n    .ascii {}\n",
        ascii_literal(panic_head(true))
    ));
    out.push_str(&format!(
        "yev_float_inf:\n    .ascii {}\n",
        ascii_literal(INF)
    ));
    out.push_str(&format!(
        "yev_float_neg_inf:\n    .ascii {}\n",
        ascii_literal(NEG_INF)
    ));
    out.push_str(&format!(
        "yev_float_range_head:\n    .ascii {}\n",
        ascii_literal(FLOAT_RANGE_HEAD)
    ));
    out.push_str(&format!(
        "yev_float_range_tail:\n    .ascii {}\n",
        ascii_literal(FLOAT_RANGE_TAIL)
    ));
    out.push_str(&format!(
        "yev_frame_head:\n    .ascii {}\n",
        ascii_literal(FRAME_HEAD)
    ));
    out.push_str(&format!(
        "yev_frame_middle:\n    .ascii {}\n",
        ascii_literal(FRAME_MIDDLE)
    ));
    out.push_str(&format!(
        "yev_frame_tail:\n    .ascii {}\n",
        ascii_literal(FRAME_TAIL)
    ));
    out.push_str("yev_newline:\n    .ascii \"\\n\"\n");
    out.push_str(&format!(
        "    .section .bss\nyev_open_paths:\n    .space 2048\nyev_open_lengths:\n    .space 2048\nyev_open_modes:\n    .space 2048\nyev_write_scratch:\n    .space {}\n    .section .rodata\n",
        WRITE_CHUNK
    ));
    out.push_str(&format!(
        "yev_cannot_open:\n    .ascii {}\n",
        ascii_literal(CANNOT_OPEN_HEAD)
    ));
    out.push_str(&format!(
        "yev_cannot_write_head:\n    .ascii {}\n",
        ascii_literal(CANNOT_WRITE_HEAD)
    ));
    out.push_str(&format!(
        "yev_open_cause:\n    .ascii {}\n",
        ascii_literal(OPEN_CAUSE)
    ));
    out.push_str(&format!(
        "yev_no_place:\n    .ascii {}\n",
        ascii_literal(NO_TABLE_ROOM)
    ));
    out.push_str(&format!(
        "yev_read_only_head:\n    .ascii {}\n",
        ascii_literal(READ_ONLY_HEAD)
    ));
    out.push_str(&format!(
        "yev_read_only_tail:\n    .ascii {}\n",
        ascii_literal(READ_ONLY_TAIL)
    ));
    out.push_str(&format!(
        "yev_byte_range_head:\n    .ascii {}\n",
        ascii_literal(BYTE_RANGE_HEAD)
    ));
    out.push_str(&format!(
        "yev_byte_range_tail:\n    .ascii {}\n",
        ascii_literal(BYTE_RANGE_TAIL)
    ));
    out.push_str(&format!(
        "yev_errno_head:\n    .ascii {}\n",
        ascii_literal(ERRNO_HEAD)
    ));
    out.push_str(&format!(
        "yev_errno_tail:\n    .ascii {}\n",
        ascii_literal(ERRNO_TAIL)
    ));
    out.push_str(&format!(
        "yev_unknown_errno:\n    .ascii {}\n",
        ascii_literal(UNKNOWN_ERRNO_HEAD)
    ));
    for &(number, cause) in ERRNO_CAUSES {
        out.push_str(&format!("yev_errno_{number}:\n    .ascii {cause:?}\n"));
    }
    out.push_str("yev_cannot_write:\n    .ascii \"cannot write through a file\"\n");
    out.push_str(&format!(
        "yev_cannot_hold:\n    .ascii {}\n",
        ascii_literal(HOLD)
    ));
    out.push_str(&format!(
        "yev_subsequence_head:\n    .ascii {}\n",
        ascii_literal(SUBSEQUENCE_HEAD)
    ));
    out.push_str(&format!(
        "yev_subsequence_middle:\n    .ascii {}\n",
        ascii_literal(SUBSEQUENCE_MIDDLE)
    ));
    out.push_str(&format!(
        "yev_subsequence_between:\n    .ascii {}\n",
        ascii_literal(SUBSEQUENCE_BETWEEN)
    ));
    out.push_str(&format!(
        "yev_subsequence_tail:\n    .ascii {}\n",
        ascii_literal(SUBSEQUENCE_TAIL)
    ));
    out.push_str(&format!(
        "yev_at_head:\n    .ascii {}\n",
        ascii_literal(AT_HEAD)
    ));
    out.push_str(&format!(
        "yev_text_byte_head:\n    .ascii {}\n",
        ascii_literal(TEXT_BYTE_HEAD)
    ));
    out.push_str(&format!(
        "yev_text_byte_middle:\n    .ascii {}\n",
        ascii_literal(TEXT_BYTE_MIDDLE)
    ));
    out.push_str(&format!(
        "yev_text_byte_tail:\n    .ascii {}\n",
        ascii_literal(TEXT_BYTE_TAIL)
    ));
    for (label, text) in [
        ("yev_text_slice_head", TEXT_SLICE_HEAD),
        ("yev_text_slice_long", TEXT_SLICE_LONG),
        ("yev_text_slice_to", TEXT_SLICE_TO),
        ("yev_text_slice_not_one", TEXT_SLICE_NOT_ONE),
        ("yev_text_slice_cut_head", TEXT_SLICE_CUT_HEAD),
        ("yev_text_slice_cut_and", TEXT_SLICE_CUT_AND),
        ("yev_text_slice_cut_tail", TEXT_SLICE_CUT_TAIL),
    ] {
        out.push_str(&format!("{label}:\n    .ascii {text:?}\n"));
    }
    out.push_str(&format!(
        "yev_at_middle:\n    .ascii {}\n",
        ascii_literal(AT_MIDDLE)
    ));
    out.push_str(&format!(
        "yev_at_tail:\n    .ascii {}\n",
        ascii_literal(AT_TAIL)
    ));
    out.push_str("yev_ft_zero:\n    .ascii \"0\"\n");
    out.push_str(&format!(
        "yev_anonymous:\n    .ascii {}\n",
        ascii_literal(ANONYMOUS)
    ));
    out.push_str(&format!(
        "yev_convert_tail:\n    .ascii {}\n",
        ascii_literal(CONVERT_TAIL)
    ));

    // The sentences the stops write, one label per sentence: a hook writes fixed bytes and reads
    // nothing, so a stop costs one write per name and no formatting at run time.
    out.push_str(hook_texts);
    out.push_str("yev_two63:\n    .quad 4890909195324358656\n");
    out.push_str("yev_neg_two63:\n    .quad 14114281232179134464\n");
    out.push_str(&format!(
        "yev_division:\n    .ascii {}\n",
        ascii_literal(DIVISION)
    ));
    out.push_str(&format!(
        "yev_remainder_by_zero:\n    .ascii {}\n",
        ascii_literal(REMAINDER_BY_ZERO)
    ));
    out.push_str(&format!(
        "yev_overflow:\n    .ascii {}\n",
        ascii_literal(OVERFLOW)
    ));
    // A build that counts its pushes prints the counts when the program ends, one line each: the
    // pushes that grew a list where it was, the pushes that copied, the pushes that copied a list
    // nothing else held, then the texts that copied and the texts that grew where they were. Each
    // counter is incremented on the path that does the thing, so the numbers say which paths the
    // assembly took rather than which paths the analysis allowed.
    let counts = if count_pushes() {
        "    mov yev_push_in_place(%rip), %rdi\n    call yev_print_i64\n    call yev_print_newline\n    mov yev_push_copy(%rip), %rdi\n    call yev_print_i64\n    call yev_print_newline\n    mov yev_push_unique_copy(%rip), %rdi\n    call yev_print_i64\n    call yev_print_newline\n    mov yev_text_copies(%rip), %rdi\n    call yev_print_i64\n    call yev_print_newline\n    mov yev_text_grows(%rip), %rdi\n    call yev_print_i64\n    call yev_print_newline\n"
    } else {
        ""
    };
    out.push_str(&format!(
        r#"
{code_section}    .globl _start
_start:
    call yev_main
{counts}    # The tasks a program never joined run before it ends (part 13 §13.4).
    xor %rdi, %rdi
    call yev_drain
    mov ${exit}, %rax
    xor %rdi, %rdi
    syscall

# write: %rdi is the stream, %rsi the bytes, %rdx how many.
yev_write:
    mov ${write}, %rax
    syscall
    ret
@@WATCH_HOOKS@@
@@BREAK_HOOKS@@
# yev_drain: run the queued tasks in the order they were spawned, until the task whose identity is
# in %rdi has finished. 0 means "until the queue is empty", which is what the run does before it
# ends. A task runs on this stack, in the identity its queue entry gives it, and the identity the
# caller was running in is restored after it: a task is not a thread, and the frames of the two are
# one stack, so the frame word is what tells them apart (docs/ydi.md).
yev_drain:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    mov %rdi, %rbx
yev_drain_loop:
    mov yev_task_head(%rip), %rax
    cmp yev_task_tail(%rip), %rax
    jae yev_drain_out
    test %rbx, %rbx
    jz yev_drain_take
    lea yev_task_done(%rip), %rcx
    cmpq $0, (%rcx,%rbx,8)
    jne yev_drain_out
yev_drain_take:
    lea yev_task_site(%rip), %rcx
    mov (%rcx,%rax,8), %r14
    add $1, %rax
    mov %rax, yev_task_head(%rip)
    mov %rax, %r13
    mov yev_task(%rip), %r12
    mov %r13, yev_task(%rip)
    {{dispatch}}
    jmp yev_drain_after
{{callers}}
yev_drain_after:
    mov %r12, yev_task(%rip)
    lea yev_task_done(%rip), %rcx
    mov $1, %rdx
    mov %rdx, (%rcx,%r13,8)
    jmp yev_drain_loop
yev_drain_out:
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    pop %rbp
    ret

# yev_task_no_room: a program queued more tasks than the run holds.
yev_task_no_room:
    # The tail the check read is the room this run has, and the spawn it refused is the next
    # identity, so the sentence names both. Nothing here returns: the run stops after the sentence,
    # which is why the registers it borrows are not saved.
    mov %rax, %r14
    lea yev_task_no_room_message(%rip), %rsi
    mov ${{TASK_ROOM_LEN}}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${{TASKS}}, %rdi
    call yev_int_text
    mov -8(%rax), %rdx
    mov %rax, %rsi
    mov $2, %rdi
    call yev_write
    lea yev_task_room_spawn(%rip), %rsi
    mov ${{TASK_ROOM_SPAWN_LEN}}, %rdx
    mov $2, %rdi
    call yev_write
    mov %r14, %rdi
    add $1, %rdi
    call yev_int_text
    mov -8(%rax), %rdx
    mov %rax, %rsi
    mov $2, %rdi
    call yev_write
    lea yev_task_room_close(%rip), %rsi
    mov ${{TASK_ROOM_CLOSE_LEN}}, %rdx
    jmp yev_fault


# open_handle: %rdi is the path's bytes, %rsi its length and %rdx 1 to make the file and 0 to open
# it for reading. It answers the file's descriptor. A file that cannot be opened stops the run here,
# naming the path, with the interpreter's code: whether it is there is not known before the program
# runs (YEV4034, part 11 §11.5).
yev_open_handle:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov %rdx, -24(%rbp)
    mov %rsi, %rdi
    add $1, %rdi
    call yev_alloc
    mov %rax, -32(%rbp)
    mov -8(%rbp), %rsi
    xor %rdx, %rdx
yev_open_path:
    cmp -16(%rbp), %rdx
    jae yev_open_terminated
    movzbl (%rsi,%rdx), %ecx
    mov %cl, (%rax,%rdx)
    inc %rdx
    jmp yev_open_path
yev_open_terminated:
    movb $0, (%rax,%rdx)
    mov ${open}, %rax
    mov -32(%rbp), %rdi
    mov $0, %rsi
    mov -24(%rbp), %rcx
    cmp $0, %rcx
    je yev_open_call
    mov $577, %rsi
    mov $420, %rdx
yev_open_call:
    syscall
    test %rax, %rax
    js yev_open_failed
    cmp ${table_entries}, %rax
    jae yev_open_no_room
    # The descriptor is the handle, and a write that fails later has only the descriptor: the path is
    # kept beside it so the message can name the file, as the interpreter's does (part 11 §11.5).
    mov -32(%rbp), %rcx
    lea yev_open_paths(%rip), %rdx
    mov %rcx, (%rdx,%rax,8)
    mov -16(%rbp), %rcx
    lea yev_open_lengths(%rip), %rdx
    mov %rcx, (%rdx,%rax,8)
    # The flags the descriptor was made with, so a write can refuse before the call: 0 is `open`,
    # which is read-only, and anything else is a `create`, which writes. The interpreter keeps the
    # same distinction in its handle (part 11 §11.5).
    mov -24(%rbp), %rcx
    lea yev_open_modes(%rip), %rdx
    mov %rcx, (%rdx,%rax,8)
    mov %rbp, %rsp
    pop %rbp
    ret
yev_open_no_room:
    lea yev_no_place(%rip), %rsi
    mov ${no_place}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall
yev_open_failed:
    # The kernel answers a failed syscall with -errno, and the cause the interpreter prints for that
    # number is the C library's word for it. This back end makes its own syscalls and has no library
    # to ask, so the word comes from the table: the number is kept and the message is written in the
    # interpreter's shape, code and all, because a run that says what went wrong is the same run on
    # either back end (part 11 §11.5).
    neg %rax
    mov %rax, %r12
    lea yev_cannot_open(%rip), %rsi
    mov ${cannot_open_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -32(%rbp), %rsi
    mov -16(%rbp), %rdx
    mov $2, %rdi
    call yev_write
    lea yev_open_cause(%rip), %rsi
    mov ${open_cause}, %rdx
    mov $2, %rdi
    call yev_write
yev_errno_dispatch:
{cause_dispatch}
yev_open_unknown_errno:
    lea yev_unknown_errno(%rip), %rsi
    mov ${unknown_errno}, %rdx
    mov $2, %rdi
    call yev_write
    mov %r12, %rdi
    call yev_print_i64_err
    jmp yev_open_errno_number
yev_open_errno_cause:
    mov $2, %rdi
    call yev_write
yev_open_errno_number:
    lea yev_errno_head(%rip), %rsi
    mov ${errno_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov %r12, %rdi
    call yev_print_i64_err
    lea yev_errno_tail(%rip), %rsi
    mov ${errno_tail}, %rdx
    mov $2, %rdi
    call yev_write
    lea yev_newline(%rip), %rsi
    mov $1, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# read_handle: %rdi is a descriptor. It answers what is left in the file from the handle's position,
# as a text: the bytes are read into `yev_read_scratch` and the answer is a run in the arena with
# its length in front of its bytes (part 16 §16.5). A file larger than that run stops the run, the
# same way a `read_bytes` of one does.
yev_read_handle:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    mov %rdi, -8(%rbp)
    xor %r9, %r9
yev_read_handle_loop:
    cmp ${read_limit}, %r9
    jae yev_read_handle_full
    mov ${read}, %rax
    mov -8(%rbp), %rdi
    lea yev_read_scratch(%rip), %rsi
    add %r9, %rsi
    mov ${read_limit}, %rdx
    sub %r9, %rdx
    syscall
    test %rax, %rax
    jle yev_read_handle_done
    add %rax, %r9
    jmp yev_read_handle_loop
yev_read_handle_full:
    mov ${read}, %rax
    mov -8(%rbp), %rdi
    lea yev_read_scratch(%rip), %rsi
    add ${read_limit}, %rsi
    mov $1, %rdx
    syscall
    test %rax, %rax
    jle yev_read_handle_done
    lea yev_cannot_hold(%rip), %rsi
    mov ${hold}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${read_limit}, %rdi
    call yev_print_i64_err
    lea yev_newline(%rip), %rsi
    mov $1, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall
yev_read_handle_done:
    mov %r9, -24(%rbp)
    mov %r9, %rdi
    add $16, %rdi
    call yev_alloc
    mov -24(%rbp), %rcx
    mov %rcx, (%rax)
    mov %rcx, 8(%rax)
    lea 16(%rax), %rdi
    lea yev_read_scratch(%rip), %rsi
    mov %rcx, %rdx
yev_read_handle_copy:
    test %rdx, %rdx
    jz yev_read_handle_copied
    movzbl (%rsi), %ecx
    mov %cl, (%rdi)
    inc %rsi
    inc %rdi
    dec %rdx
    jmp yev_read_handle_copy
yev_read_handle_copied:
    lea 16(%rax), %rax
    mov %rbp, %rsp
    pop %rbp
    ret

# write_handle: %rdi is a descriptor and %rsi a text, whose length is the word in front of its bytes.
# A write the file does not take stops the run rather than dropping the bytes silently.
yev_write_handle:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov -8(%rsi), %rax
    mov %rax, -24(%rbp)
yev_write_handle_loop:
    mov -24(%rbp), %rdx
    test %rdx, %rdx
    jz yev_write_handle_done
    mov ${write}, %rax
    mov -8(%rbp), %rdi
    mov -16(%rbp), %rsi
    syscall
    test %rax, %rax
    jle yev_write_handle_failed
    mov -16(%rbp), %rcx
    add %rax, %rcx
    mov %rcx, -16(%rbp)
    mov -24(%rbp), %rcx
    sub %rax, %rcx
    mov %rcx, -24(%rbp)
    jmp yev_write_handle_loop
yev_write_handle_done:
    mov %rbp, %rsp
    pop %rbp
    ret
yev_write_handle_failed:
    # A write the file does not take says what the interpreter says: the code, the file, and the
    # system's word for the error. The descriptor is at -8(%rbp) and its path was kept when it was
    # opened, because this routine is handed the descriptor and nothing else.
    neg %rax
    mov %rax, %r12
    lea yev_cannot_write_head(%rip), %rsi
    mov ${cannot_write_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rcx
    lea yev_open_paths(%rip), %rax
    mov (%rax,%rcx,8), %rsi
    lea yev_open_lengths(%rip), %rax
    mov (%rax,%rcx,8), %rdx
    mov $2, %rdi
    call yev_write
    lea yev_open_cause(%rip), %rsi
    mov ${open_cause}, %rdx
    mov $2, %rdi
    call yev_write
    jmp yev_errno_dispatch

# write_check: %rdi is a descriptor a write is about to be made through. A descriptor this program
# opened for reading stops the run before the call, with the interpreter's own sentence and the
# file's name: the kernel would answer the write with EBADF and the run would say `YEV4035`, which is
# a different condition and a different code.
yev_write_check:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    lea yev_open_modes(%rip), %rax
    mov (%rax,%rdi,8), %rax
    test %rax, %rax
    jnz yev_write_check_done
    lea yev_read_only_head(%rip), %rsi
    mov ${read_only_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rcx
    lea yev_open_paths(%rip), %rax
    mov (%rax,%rcx,8), %rsi
    lea yev_open_lengths(%rip), %rax
    mov (%rax,%rcx,8), %rdx
    mov $2, %rdi
    call yev_write
    lea yev_read_only_tail(%rip), %rsi
    mov ${read_only_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall
yev_write_check_done:
    mov %rbp, %rsp
    pop %rbp
    ret

# write_bytes: %rdi is a descriptor and %rsi a list of bytes, whose length is the word at its start
# and whose elements are eight bytes each. The low byte of each element is written, in chunks of the
# scratch run, and a value outside 0 to 255 stops the run with the interpreter's sentence rather
# than writing a byte that is not the number the program gave.
yev_write_bytes:
    push %rbp
    mov %rsp, %rbp
    sub $48, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov (%rsi), %rax
    mov %rax, -24(%rbp)
    movq $0, -32(%rbp)
yev_write_bytes_loop:
    mov -32(%rbp), %rax
    cmp -24(%rbp), %rax
    jae yev_write_bytes_done
    lea yev_write_scratch(%rip), %r8
    xor %r9, %r9
yev_write_bytes_fill:
    cmp ${chunk}, %r9
    jae yev_write_bytes_flush
    mov -32(%rbp), %rax
    cmp -24(%rbp), %rax
    jae yev_write_bytes_flush
    mov -16(%rbp), %rcx
    mov 8(%rcx,%rax,8), %rdx
    cmp $0, %rdx
    jl yev_write_bytes_range
    cmp $255, %rdx
    jg yev_write_bytes_range
    mov %dl, (%r8,%r9)
    inc %r9
    # `incq` is not in the mnemonic set this target's assembler has, which is exactly the set the
    # emitter writes, and neither is `add` into memory: the counter goes up the way the emitter
    # writes it, through a register.
    mov -32(%rbp), %rax
    add $1, %rax
    mov %rax, -32(%rbp)
    jmp yev_write_bytes_fill
yev_write_bytes_flush:
    test %r9, %r9
    jz yev_write_bytes_done
    mov %r9, %rdx
    mov %r8, %rsi
    mov -8(%rbp), %rdi
    mov ${write}, %rax
    syscall
    test %rax, %rax
    jle yev_write_bytes_failed
    jmp yev_write_bytes_loop
yev_write_bytes_done:
    mov %rbp, %rsp
    pop %rbp
    ret
yev_write_bytes_failed:
    # The same stop `write_handle` raises: the code, the file, and the system's word for the error.
    neg %rax
    mov %rax, %r12
    lea yev_cannot_write_head(%rip), %rsi
    mov ${cannot_write_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rcx
    lea yev_open_paths(%rip), %rax
    mov (%rax,%rcx,8), %rsi
    lea yev_open_lengths(%rip), %rax
    mov (%rax,%rcx,8), %rdx
    mov $2, %rdi
    call yev_write
    lea yev_open_cause(%rip), %rsi
    mov ${open_cause}, %rdx
    mov $2, %rdi
    call yev_write
    jmp yev_errno_dispatch
yev_write_bytes_range:
    mov %rdx, -40(%rbp)
    lea yev_byte_range_head(%rip), %rsi
    mov ${byte_range_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -40(%rbp), %rdi
    call yev_int_text
    mov -8(%rax), %rdx
    mov %rax, %rsi
    mov $2, %rdi
    call yev_write
    lea yev_byte_range_tail(%rip), %rsi
    mov ${byte_range_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# read_file: %rdi is the path's bytes and %rsi its length. It answers 0 when the file cannot be
# opened, and otherwise a handle to a run holding the file's length and then its bytes, in the arena.
# A file larger than the bytes a run holds for one stops the run rather than answering part of it.
# The bytes are read into `yev_read_scratch`, one run of them in `.bss` that every call uses: a
# program that reads a project's files calls this hundreds of times, and a mebibyte of the arena per
# call would stop it at the seventh. Only the answer, a list of the file's bytes, is the arena's.
yev_read_file:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov %rsi, %rdi
    add $1, %rdi
    call yev_alloc
    mov %rax, -48(%rbp)
    mov -8(%rbp), %rsi
    xor %rdx, %rdx
yev_read_file_path:
    cmp -16(%rbp), %rdx
    jae yev_read_file_terminated
    movzbl (%rsi,%rdx), %ecx
    mov %cl, (%rax,%rdx)
    inc %rdx
    jmp yev_read_file_path
yev_read_file_terminated:
    movb $0, (%rax,%rdx)
    mov ${open}, %rax
    mov -48(%rbp), %rdi
    mov $0, %rsi
    mov $0, %rdx
    syscall
    test %rax, %rax
    js yev_read_file_none
    mov %rax, -24(%rbp)
    lea yev_read_scratch(%rip), %rax
    mov %rax, -32(%rbp)
    xor %r9, %r9
yev_read_file_loop:
    cmp ${read_limit}, %r9
    jae yev_read_file_full
    mov ${read}, %rax
    mov -24(%rbp), %rdi
    mov -32(%rbp), %rsi
    add %r9, %rsi
    mov ${read_limit}, %rdx
    sub %r9, %rdx
    syscall
    # Zero is the end of the file and a negative answer is a read that failed, and they are not the
    # same answer: a directory opens and then refuses to be read, and answering it as an empty file
    # makes "there is nothing here to read" and "there is nothing in it" one value (part 20 §20.5).
    test %rax, %rax
    js yev_read_file_none
    jz yev_read_file_done
    add %rax, %r9
    jmp yev_read_file_loop
yev_read_file_full:
    # The run is full, and a full run is not a file that is too large: one more byte decides it. A
    # file of exactly the bytes a call holds answers all of them, and only a byte that is there
    # past the end makes the file larger than the bytes a run holds for one.
    mov ${read}, %rax
    mov -24(%rbp), %rdi
    lea yev_read_scratch(%rip), %rsi
    add ${read_limit}, %rsi
    mov $1, %rdx
    syscall
    test %rax, %rax
    js yev_read_file_none
    jz yev_read_file_done
    mov -24(%rbp), %rdi
    mov ${close}, %rax
    syscall
    lea yev_file_size(%rip), %rsi
    mov ${file_size}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${read_limit}, %rdi
    call yev_print_i64_err
    lea yev_newline(%rip), %rsi
    mov $1, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall
yev_read_file_done:
    mov -24(%rbp), %rdi
    mov ${close}, %rax
    syscall
    # The answer is a list with one slot of eight bytes for each byte of the file, and the bytes
    # themselves are in the arena too - the read put them there one byte a byte before this. A run
    # that cannot hold both stops here rather than inside the allocator, so the sentence names the
    # file and its size: a file small enough to read can still be too large to answer. The bytes the
    # read holds were left out of this sum once, and the arena stopped the run at about half the size
    # this check allowed, which is the defect that made the row for `YEV5035` false.
    mov %r9, -56(%rbp)
    mov %r9, %rdi
    add $1, %rdi
    imul $8, %rdi
    add %r9, %rdi
    add $8, %rdi
    mov yev_heap(%rip), %rcx
    add %rdi, %rcx
    lea yev_arena+{arena}(%rip), %rdx
    cmp %rdx, %rcx
    ja yev_read_file_no_room
    mov -32(%rbp), %r8
    mov %r9, -40(%rbp)
    mov %r9, %rdi
    add $8, %rdi
    call yev_alloc
    mov -40(%rbp), %r9
    mov %r9, (%rax)
    xor %rdx, %rdx
yev_read_file_copy:
    cmp %r9, %rdx
    jae yev_read_file_copied
    movzbl (%r8,%rdx), %esi
    mov %sil, 8(%rax,%rdx)
    inc %rdx
    jmp yev_read_file_copy
yev_read_file_copied:
    mov %rbp, %rsp
    pop %rbp
    ret
yev_read_file_no_room:
    lea yev_no_room(%rip), %rsi
    mov ${no_file_room}, %rdx
    mov $2, %rdi
    call yev_write
    mov -56(%rbp), %rdi
    call yev_print_i64_err
    lea yev_newline(%rip), %rsi
    mov $1, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall
yev_read_file_none:
    xor %rax, %rax
    mov %rbp, %rsp
    pop %rbp
    ret

# float_text: %rdi is the bits of the float, and the answer is a text holding the form the
# comparison stands on. The digits are the float formatter's own: the flag tells it to answer a run
# instead of writing to the stream, and the form is the plain one, so a value outside the plain range
# stops rather than answering `print`'s form (part 20 §20.2).
yev_float_text:
    push %rbp
    mov %rsp, %rbp
    # The plain range is a fact about the value's bits, and for a positive float the bit pattern
    # orders the same way the value does: a magnitude below the bits of 1e-4 or at least the bits of
    # 1e16 is outside the plain form, and the sign is not part of the comparison (part 20 §20.2).
    mov %rdi, %rax
    movabs $9223372036854775807, %rcx
    and %rcx, %rax
    movq $1, yev_ft_answer(%rip)
    movabs $4846369599423283200, %rcx
    cmp %rcx, %rax
    jae yev_ft_range_exponent
    test %rax, %rax
    jz yev_ft_range_ok
    movabs $4547007122018943789, %rcx
    cmp %rcx, %rax
    jae yev_ft_range_ok
yev_ft_range_exponent:
    # Outside the plain range the written form is the exponent form, which is a different shape of
    # the same digits rather than a different rendering (part 20 §20.2).
    movq $2, yev_ft_answer(%rip)
yev_ft_range_ok:
    call yev_print_float
    movq $0, yev_ft_answer(%rip)
    mov %rbp, %rsp
    pop %rbp
    ret

# fp_scan: %rdi is a text handle, and the answer is 1 in %rax when the whole text is a decimal and 0
# when it is not (part 20 §20.2). A decimal is an optional sign, digits with an optional point, and
# an optional exponent carrying a sign of its own and at least one digit; anything else, and a text
# with no digit at all, is not one.
#
# The number is left in the static area so that the parse can compare it without reading the text
# again: yev_fp_digits holds its significant digits as their characters with the leading zeros
# stripped, yev_fp_count of them, so the value is `0.<digits> * 10^point` with yev_fp_point that
# point. yev_fp_sign is 1 when the text began with a minus, yev_fp_zero is 1 when every digit was
# zero, and yev_fp_sticky is 1 when a nonzero digit was dropped because the buffer was full - a digit
# the comparison still has to see, which is what the flag is for.
yev_fp_scan:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r9
    push %r12
    push %r13
    push %r14
    push %r15
    mov -8(%rdi), %r12
    xor %r13, %r13
    xor %r14, %r14
    xor %r15, %r15
    xor %r9, %r9
    xor %rbx, %rbx
    xor %r10, %r10
    movq $0, yev_fp_point(%rip)
    movq $0, yev_fp_sign(%rip)
    movq $0, yev_fp_sticky(%rip)
    movq $1, yev_fp_zero(%rip)
    test %r12, %r12
    jz yev_fp_no
    movzbl (%rdi), %eax
    cmp $43, %eax
    je yev_fp_sign_plus
    cmp $45, %eax
    jne yev_fp_int
    movq $1, yev_fp_sign(%rip)
yev_fp_sign_plus:
    inc %r13
yev_fp_int:
    cmp %r12, %r13
    jae yev_fp_after_int
    movzbl (%rdi,%r13), %eax
    mov %eax, %ecx
    sub $48, %ecx
    cmp $9, %ecx
    ja yev_fp_after_int
    inc %r13
    inc %r15
    inc %r9
    test %ecx, %ecx
    jnz yev_fp_int_put
    test %rbx, %rbx
    jnz yev_fp_int_put
    inc %r14
    jmp yev_fp_int
yev_fp_int_put:
    test %ecx, %ecx
    jz yev_fp_int_store
    movq $0, yev_fp_zero(%rip)
yev_fp_int_store:
    cmp $800, %rbx
    jae yev_fp_int_drop
    lea yev_fp_digits(%rip), %rdx
    mov %al, (%rdx,%rbx)
    inc %rbx
    jmp yev_fp_int
yev_fp_int_drop:
    test %ecx, %ecx
    jz yev_fp_int
    movq $1, yev_fp_sticky(%rip)
    jmp yev_fp_int
yev_fp_after_int:
    cmp %r12, %r13
    jae yev_fp_exp
    movzbl (%rdi,%r13), %eax
    cmp $46, %eax
    jne yev_fp_exp
    inc %r13
yev_fp_frac:
    cmp %r12, %r13
    jae yev_fp_exp
    movzbl (%rdi,%r13), %eax
    mov %eax, %ecx
    sub $48, %ecx
    cmp $9, %ecx
    ja yev_fp_exp
    inc %r13
    inc %r9
    test %ecx, %ecx
    jnz yev_fp_frac_put
    test %rbx, %rbx
    jnz yev_fp_frac_put
    inc %r14
    jmp yev_fp_frac
yev_fp_frac_put:
    test %ecx, %ecx
    jz yev_fp_frac_store
    movq $0, yev_fp_zero(%rip)
yev_fp_frac_store:
    cmp $800, %rbx
    jae yev_fp_frac_drop
    lea yev_fp_digits(%rip), %rdx
    mov %al, (%rdx,%rbx)
    inc %rbx
    jmp yev_fp_frac
yev_fp_frac_drop:
    test %ecx, %ecx
    jz yev_fp_frac
    movq $1, yev_fp_sticky(%rip)
    jmp yev_fp_frac
yev_fp_exp:
    cmp %r12, %r13
    jae yev_fp_end
    movzbl (%rdi,%r13), %eax
    cmp $101, %eax
    je yev_fp_exp_sign
    cmp $69, %eax
    jne yev_fp_end
yev_fp_exp_sign:
    inc %r13
    xor %r8, %r8
    cmp %r12, %r13
    jae yev_fp_no
    movzbl (%rdi,%r13), %eax
    cmp $43, %eax
    je yev_fp_exp_plus
    cmp $45, %eax
    jne yev_fp_exp_digits
    mov $1, %r8
yev_fp_exp_plus:
    inc %r13
yev_fp_exp_digits:
    xor %r10, %r10
    xor %r11, %r11
yev_fp_exp_loop:
    cmp %r12, %r13
    jae yev_fp_exp_end
    movzbl (%rdi,%r13), %eax
    sub $48, %eax
    cmp $9, %eax
    ja yev_fp_no
    # An exponent past a hundred thousand puts the value outside the type whatever the digits are,
    # so it stops accumulating rather than overflowing the register.
    cmp $100000, %r10
    ja yev_fp_exp_next
    imul $10, %r10, %r10
    add %rax, %r10
yev_fp_exp_next:
    inc %r13
    inc %r11
    jmp yev_fp_exp_loop
yev_fp_exp_end:
    test %r11, %r11
    jz yev_fp_no
    test %r8, %r8
    jz yev_fp_end
    neg %r10
yev_fp_end:
    cmp %r12, %r13
    jne yev_fp_no
    test %r9, %r9
    jz yev_fp_no
    mov %r15, %rax
    sub %r14, %rax
    add %r10, %rax
    mov %rax, yev_fp_point(%rip)
    mov %rbx, yev_fp_count(%rip)
    mov $1, %rax
    jmp yev_fp_done
yev_fp_no:
    xor %eax, %eax
yev_fp_done:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %r9
    pop %rbx
    pop %rbp
    ret

# fp_cmp: %rdi is a candidate's mantissa and %esi its exponent, so the candidate is `%rdi * 2^%esi`,
# and the answer is -1 in %rax when the text's decimal is below it, 0 when the two are the same
# value, and 1 when the text's decimal is above it.
#
# The comparison is exact and it is a comparison of digit strings: the candidate's expansion is the
# formatter's own exact one (part 07 §7.1), and the text's decimal is the scanner's digits and point.
# A digit string with its leading zeros gone is `0.<digits> * 10^point`, and `0.<digits>` is at least
# a tenth and below one, so the larger point is the larger value and equal points are compared digit
# by digit with the shorter side padded by zeros. Nothing here rounds.
yev_fp_cmp:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rdi, %r12
    mov %esi, %r13d
    # A candidate of zero has no digits to expand, and the formatter's expansion of it would be the
    # zero's own text: the comparison against zero is the text's own zero flag and sign.
    test %r12, %r12
    jz yev_fp_cmp_zero
    lea yev_ft_limbs(%rip), %rdx
    lea yev_ft_da(%rip), %rcx
    mov %r12, %rdi
    mov %r13d, %esi
    call yev_ft_decimal
    mov %rax, %r14
    mov %r11d, %r15d
    # The candidate's digits end where the trailing zeros begin: they are the same value without them,
    # and the text's own trailing zeros are dropped the same way below.
    lea yev_ft_da(%rip), %rsi
    jmp yev_fp_cmp_trim_candidate
yev_fp_cmp_trim_candidate:
    test %r14, %r14
    jz yev_fp_cmp_candidate_trimmed
    movzbl -1(%rsi,%r14), %eax
    cmp $48, %eax
    jne yev_fp_cmp_candidate_trimmed
    dec %r14
    jmp yev_fp_cmp_trim_candidate
yev_fp_cmp_candidate_trimmed:
    # The text's own digits, in the scanner's buffer, with the same trailing zeros dropped.
    mov yev_fp_count(%rip), %rbx
    lea yev_fp_digits(%rip), %rdi
yev_fp_cmp_trim_text:
    test %rbx, %rbx
    jz yev_fp_cmp_text_trimmed
    movzbl -1(%rdi,%rbx), %eax
    cmp $48, %eax
    jne yev_fp_cmp_text_trimmed
    dec %rbx
    jmp yev_fp_cmp_trim_text
yev_fp_cmp_text_trimmed:
    # A text of no digits at all is a zero, and the candidate is not one here, so the text is below.
    cmpq $0, yev_fp_zero(%rip)
    jne yev_fp_cmp_less
    # The larger point is the larger value, and the candidate's own digits are never empty here.
    mov yev_fp_point(%rip), %eax
    cmp %r15d, %eax
    jg yev_fp_cmp_greater
    jl yev_fp_cmp_less
    # Equal points: digit by digit, the shorter side padded with zeros.
    xor %r8, %r8
yev_fp_cmp_digits:
    cmp %r14, %r8
    jae yev_fp_cmp_text_longer
    cmp %rbx, %r8
    jae yev_fp_cmp_candidate_longer
    movzbl (%rsi,%r8), %eax
    movzbl (%rdi,%r8), %ecx
    cmp %ecx, %eax
    ja yev_fp_cmp_less
    jb yev_fp_cmp_greater
    inc %r8
    jmp yev_fp_cmp_digits
yev_fp_cmp_text_longer:
    # The candidate's digits ran out. The text is larger when any digit it still has is not a zero.
    cmp %rbx, %r8
    jae yev_fp_cmp_equal
    movzbl (%rdi,%r8), %ecx
    cmp $48, %ecx
    jne yev_fp_cmp_greater
    inc %r8
    jmp yev_fp_cmp_text_longer
yev_fp_cmp_candidate_longer:
    # The text's digits ran out. The candidate is larger when any digit it still has is not a zero.
    cmp %r14, %r8
    jae yev_fp_cmp_equal
    movzbl (%rsi,%r8), %eax
    cmp $48, %eax
    jne yev_fp_cmp_less
    inc %r8
    jmp yev_fp_cmp_candidate_longer
yev_fp_cmp_zero:
    # The candidate is zero, so the text is above it unless the text is a zero too.
    cmpq $0, yev_fp_zero(%rip)
    jne yev_fp_cmp_equal
    jmp yev_fp_cmp_greater
yev_fp_cmp_greater:
    mov $1, %rax
    jmp yev_fp_cmp_done
yev_fp_cmp_less:
    mov $-1, %rax
    jmp yev_fp_cmp_done
yev_fp_cmp_equal:
    xor %eax, %eax
yev_fp_cmp_done:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    pop %rbp
    ret

# float_parse: %rdi is a text handle. Answers 1 in %rax when the text names a value this language
# holds and 0 when it does not, and the value's bits in %rdx when it does (part 20 §20.2,
# YEV-STD-16).
#
# The value is the nearest float to the decimal the text holds, and the search is exact rather than
# approximate: `yev_fp_cmp` compares the text against a candidate's own exact expansion, so nothing
# here rounds twice and there is no estimate that could be wrong. The candidates are the finite
# positives by their bit pattern, which orders the same way their values do: the search finds the
# largest of them at or below the text, and the midpoint between it and the next one decides which
# of the two is nearer. A text past the midpoint beyond the largest finite float names no value,
# because an infinity is not a value a `Float64` holds.
yev_float_parse:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    sub $32, %rsp
    call yev_fp_scan
    test %rax, %rax
    jz yev_fp_parse_none
    cmpq $0, yev_fp_zero(%rip)
    jne yev_fp_parse_zero
    # Below the smallest subnormal the text either rounds to zero or to that one value.
    mov $1, %rdi
    mov $-1074, %esi
    call yev_fp_cmp
    cmp $0, %rax
    jl yev_fp_parse_below_min
    mov $1, %r12
    movabs $0x7FEFFFFFFFFFFFFF, %rbx
yev_fp_parse_search:
    cmp %rbx, %r12
    jae yev_fp_parse_found
    mov %rbx, %rax
    sub %r12, %rax
    shr $1, %rax
    add %r12, %rax
    inc %rax
    mov %rax, %r13
    mov %r13, %rax
    mov %rax, %rcx
    shr $52, %rcx
    movabs $0x7FF, %rdx
    and %rdx, %rcx
    movabs $0xFFFFFFFFFFFFF, %rdx
    and %rdx, %rax
    test %rcx, %rcx
    jz yev_fp_parse_sub
    movabs $0x10000000000000, %rdx
    or %rdx, %rax
    sub $1075, %rcx
    jmp yev_fp_parse_try
yev_fp_parse_sub:
    mov $-1074, %ecx
yev_fp_parse_try:
    mov %rax, %rdi
    mov %ecx, %esi
    call yev_fp_cmp
    cmp $0, %rax
    jl yev_fp_parse_down
    mov %r13, %r12
    jmp yev_fp_parse_search
yev_fp_parse_down:
    lea -1(%r13), %rbx
    jmp yev_fp_parse_search
yev_fp_parse_found:
    # %r12 is the largest bit pattern at or below the text, and the midpoint to the next one
    # decides: above it the next is nearer, below it this one is, and on it the even mantissa is.
    mov %r12, %rax
    mov %rax, %rcx
    shr $52, %rcx
    movabs $0x7FF, %rdx
    and %rdx, %rcx
    movabs $0xFFFFFFFFFFFFF, %rdx
    and %rdx, %rax
    test %rcx, %rcx
    jz yev_fp_parse_mid_sub
    movabs $0x10000000000000, %rdx
    or %rdx, %rax
    sub $1075, %rcx
    jmp yev_fp_parse_mid
yev_fp_parse_mid_sub:
    mov $-1074, %ecx
yev_fp_parse_mid:
    mov %rax, %r14
    lea (%rax,%rax), %rdi
    inc %rdi
    lea -1(%rcx), %esi
    call yev_fp_cmp
    cmp $0, %rax
    jl yev_fp_parse_answer_low
    jg yev_fp_parse_answer_up
    # The low bit of the mantissa decides a tie: the even one is nearer.
    mov $1, %rax
    and %rax, %r14
    jz yev_fp_parse_answer_low
yev_fp_parse_answer_up:
    lea 1(%r12), %r12
    movabs $0x7FF0000000000000, %rax
    cmp %rax, %r12
    jae yev_fp_parse_none
yev_fp_parse_answer_low:
    mov %r12, %rdx
    jmp yev_fp_parse_sign
yev_fp_parse_below_min:
    mov $1, %rdi
    mov $-1075, %esi
    call yev_fp_cmp
    cmp $0, %rax
    jg yev_fp_parse_one
    xor %edx, %edx
    jmp yev_fp_parse_sign
yev_fp_parse_one:
    mov $1, %edx
    jmp yev_fp_parse_sign
yev_fp_parse_zero:
    xor %edx, %edx
yev_fp_parse_sign:
    cmpq $0, yev_fp_sign(%rip)
    je yev_fp_parse_yes
    movabs $0x8000000000000000, %rax
    or %rax, %rdx
yev_fp_parse_yes:
    mov $1, %rax
    jmp yev_fp_parse_done
yev_fp_parse_none:
    xor %eax, %eax
    xor %edx, %edx
yev_fp_parse_done:
    add $32, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    pop %rbp
    ret

# int_text: %rdi is the number, and the answer is a text holding its decimal digits, in the arena
# with the length in the eight bytes in front of them. The magnitude is taken as an unsigned value,
# so the one Int64 whose magnitude does not fit a positive Int64 converts like the rest: `neg` leaves
# it as it is and the division reads it as 2^63 (part 20 §20.2).
yev_int_text:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    mov %rdi, %rax
    xor %r8, %r8
    test %rax, %rax
    jns yev_int_text_digits
    mov $1, %r8
    neg %rax
yev_int_text_digits:
    lea -1(%rbp), %r10
    mov %r10, %r9
    mov $10, %rcx
yev_int_text_loop:
    xor %rdx, %rdx
    div %rcx
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    test %rax, %rax
    jnz yev_int_text_loop
    test %r8, %r8
    jz yev_int_text_built
    dec %r9
    movb $45, (%r9)
yev_int_text_built:
    mov %r10, %r11
    sub %r9, %r11
    lea 16(%r11), %rdi
    call yev_alloc
    mov %r11, (%rax)
    mov %r11, 8(%rax)
    lea 16(%rax), %rdi
    mov %r9, %rsi
    mov %r11, %rcx
yev_int_text_copy:
    test %rcx, %rcx
    jz yev_int_text_copied
    movzbl (%rsi), %edx
    mov %dl, (%rdi)
    inc %rsi
    inc %rdi
    dec %rcx
    jmp yev_int_text_copy
yev_int_text_copied:
    add $16, %rax
    mov %rbp, %rsp
    pop %rbp
    ret

# alloc: %rdi is the size in bytes, and the answer is the handle of a run of slots this program owns.
# The arena is a fixed run of bytes in `.bss` and nothing is ever freed: YEV's lists and maps are
# values, `push` answers a new one, and no instruction writes into one already built, so a bump
# allocator is exact for every program this subset compiles (part 16 §16.5).
yev_alloc:
    mov yev_heap(%rip), %rax
    lea (%rax,%rdi), %rcx
    lea yev_arena+{arena}(%rip), %rdx
    cmp %rdx, %rcx
    ja yev_fault_memory
    mov %rcx, yev_heap(%rip)
    ret

yev_fault_memory:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    lea yev_memory(%rip), %rsi
    mov ${memory}, %rdx
    mov $2, %rdi
    call yev_write
    mov yev_heap(%rip), %rdi
    lea yev_arena(%rip), %rax
    sub %rax, %rdi
    call yev_fault_number
    lea yev_memory_of(%rip), %rsi
    mov ${memory_of}, %rdx
    mov $2, %rdi
    call yev_write
    lea yev_memory_size(%rip), %rsi
    mov ${memory_size}, %rdx
    mov $2, %rdi
    call yev_write
    lea yev_memory_asked(%rip), %rsi
    mov ${memory_asked}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_fault_number
    mov %rbp, %rsp
    pop %rbp
    lea yev_memory_newline(%rip), %rsi
    mov $1, %rdx
    jmp yev_fault

# fault_number: %rdi is the number to write to stderr, in decimal. It builds the digits on the stack
# rather than calling `yev_int_text`, because that one allocates and the arena is what just ran out.
yev_fault_number:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, %rax
    lea -1(%rbp), %r10
    mov %r10, %r9
    mov $10, %rcx
yev_fault_number_loop:
    xor %rdx, %rdx
    div %rcx
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    test %rax, %rax
    jnz yev_fault_number_loop
    mov %r10, %rdx
    sub %r9, %rdx
    mov %r9, %rsi
    mov $2, %rdi
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

# print_space: %dil is the byte to write.
yev_print_space:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %dil, -1(%rbp)
    lea -1(%rbp), %rsi
    mov $1, %rdx
    mov $1, %rdi
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

yev_print_newline:
    mov $10, %rdi
    jmp yev_print_space

# print_i64: %rdi is the number.
yev_print_i64:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    lea -1(%rbp), %rsi
    mov %rsi, %r9
    mov %rdi, %rax
    xor %r8, %r8
    test %rax, %rax
    jns 1f
    mov $1, %r8
    neg %rax
1:
    mov $10, %rcx
2:
    xor %rdx, %rdx
    div %rcx
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    test %rax, %rax
    jnz 2b
    test %r8, %r8
    jz 3f
    dec %r9
    movb $45, (%r9)
3:
    mov %rsi, %rdx
    sub %r9, %rdx
    mov %r9, %rsi
    mov $1, %rdi
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

# print_i64_list: %rdi is a list of Int64, written as `[1, 2, 3]`. The run's first slot is its
# length and the elements are the slots after it, so the walk is a position and a compare. The
# handle, the length and the position live in this frame rather than in registers: `yev_print_i64`
# is called once per element and clobbers every argument register, and the caller-saved ones are
# the whole of what a leaf routine has. The brackets and the separator are written with
# `yev_write`, which is what every other routine in this file writes text with.
yev_print_i64_list:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, -8(%rbp)
    mov (%rdi), %rax
    mov %rax, -16(%rbp)
    movq $0, -24(%rbp)
    mov $1, %rdi
    lea yev_list_open(%rip), %rsi
    mov $1, %rdx
    call yev_write
1:
    mov -24(%rbp), %rax
    cmp -16(%rbp), %rax
    jae 2f
    test %rax, %rax
    jz 3f
    mov $1, %rdi
    lea yev_list_comma(%rip), %rsi
    mov $2, %rdx
    call yev_write
3:
    mov -8(%rbp), %rcx
    mov -24(%rbp), %rax
    mov 8(%rcx,%rax,8), %rdi
    call yev_print_i64
    mov -24(%rbp), %rax
    inc %rax
    mov %rax, -24(%rbp)
    jmp 1b
2:
    mov $1, %rdi
    lea yev_list_close(%rip), %rsi
    mov $1, %rdx
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

# print_i64_err: %rdi is the number, written to standard error, so a stop that names the numbers
# this run had keeps its sentence and the program's own output apart.
yev_print_i64_err:
    push %rbp
    mov %rsp, %rbp
    sub $64, %rsp
    lea -1(%rbp), %rsi
    mov %rsi, %r9
    mov %rdi, %rax
    xor %r8, %r8
    test %rax, %rax
    jns 1f
    mov $1, %r8
    neg %rax
1:
    mov $10, %rcx
2:
    xor %rdx, %rdx
    div %rcx
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    test %rax, %rax
    jnz 2b
    test %r8, %r8
    jz 3f
    dec %r9
    movb $45, (%r9)
3:
    mov %rsi, %rdx
    sub %r9, %rdx
    mov %r9, %rsi
    mov $2, %rdi
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

# fault_float_range: %rsi is the text of the value that left the range and %rdx its length. The
# sentence is the interpreter's, so a stop reads the same on either path (part 07 §7.1).
yev_fault_float_range:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rsi, -8(%rbp)
    mov %rdx, -16(%rbp)
    lea yev_float_range_head(%rip), %rsi
    mov ${float_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rsi
    mov -16(%rbp), %rdx
    mov $2, %rdi
    call yev_write
    lea yev_float_range_tail(%rip), %rsi
    mov ${float_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# key_equal: %rdi and %rsi are pointers to two keys, %rdx the kind (0 Int64, 1 Bool, 2 String), and
# %al is 1 when they are the same key. A text key is compared by its bytes, so two texts that read
# the same are one key however many handles they are (part 10 §10.3).
yev_key_equal:
    cmp $2, %rdx
    je 1f
    mov (%rdi), %rax
    cmp (%rsi), %rax
    sete %al
    ret
1:
    mov (%rdi), %rdi
    mov (%rsi), %rsi
    jmp yev_text_equal

# map_find: %rdi is the map, %rsi the pointer to the key, %rdx the key's slots, %rcx the value's
# slots and %r8 the key kind. The answer is the entry's index in %rax, or -1 when the key is not
# there. The entries are scanned in the order they were written (part 10 §10.3).
yev_map_find:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rdi, %r12
    mov %rsi, %r13
    mov %rdx, %r14
    mov %rcx, %r15
    mov %r8, %rbx
    xor %rax, %rax
    mov (%r12), %rcx
2:
    cmp %rcx, %rax
    jae 9f
    mov %rax, %rdx
    lea (%r14,%r15), %rsi
    imul %rsi, %rdx
    lea 8(%r12,%rdx,8), %rdi
    push %rax
    push %rcx
    mov %r13, %rsi
    mov %rbx, %rdx
    call yev_key_equal
    mov %al, %r9b
    pop %rcx
    pop %rax
    test %r9b, %r9b
    jnz 8f
    inc %rax
    jmp 2b
8:
    jmp 7f
9:
    mov $-1, %rax
7:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    mov %rbp, %rsp
    pop %rbp
    ret

# map_insert: %rdi is the map, %rsi the pointer to the key, %rdx the key's slots, %rcx the value's
# slots, %r8 the key kind and %r9 the pointer to the value. A key that is already there keeps the
# place it was first written in and takes the new value; a new key is appended (part 10 §10.3).
yev_map_insert:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rdi, %r12
    mov %rsi, %r13
    mov %rdx, %r14
    mov %rcx, %r15
    mov %r8, %rbx
    push %r9
    call yev_map_find
    pop %r9
    cmp $-1, %rax
    jne 1f
    mov (%r12), %rax
    lea 1(%rax), %rcx
    mov %rcx, (%r12)
1:
    mov %rax, %rdx
    lea (%r14,%r15), %rsi
    imul %rsi, %rdx
    lea 8(%r12,%rdx,8), %rdi
    xor %rcx, %rcx
2:
    cmp %r14, %rcx
    jae 3f
    mov (%r13,%rcx,8), %rdx
    mov %rdx, (%rdi,%rcx,8)
    inc %rcx
    jmp 2b
3:
    lea (%rdi,%r14,8), %rdi
    xor %rcx, %rcx
4:
    cmp %r15, %rcx
    jae 5f
    mov (%r9,%rcx,8), %rdx
    mov %rdx, (%rdi,%rcx,8)
    inc %rcx
    jmp 4b
5:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    mov %rbp, %rsp
    pop %rbp
    ret

# panic: %rdi is the handle of the report the lowering built, %rsi the head to print before it and
# %rdx the head's length. The frames are the calls in progress, innermost first, which is what the
# interpreter names: the stack is walked from the depth this run is at, and each frame carries the
# callee's written name and the line its call is written on (part 12 §12.8).
yev_panic:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov %rdx, -24(%rbp)
    mov -16(%rbp), %rsi
    mov -24(%rbp), %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rsi
    mov -8(%rsi), %rdx
    mov $2, %rdi
    call yev_write
    # A failure inside a task names the task and the one that spawned it, and not the frames of the
    # run: the interpreter's report reads the same way, and a task's frames are its own chain.
    mov yev_task(%rip), %rbx
    test %rbx, %rbx
    jz 3f
    lea yev_task_failed_head(%rip), %rsi
    mov ${task_failed_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov %rbx, %rdi
    call yev_print_i64_err
    lea yev_task_parent(%rip), %rcx
    mov (%rcx,%rbx,8), %rdi
    test %rdi, %rdi
    jz 4f
    lea yev_task_failed_parent(%rip), %rsi
    mov ${task_failed_parent}, %rdx
    push %rdi
    mov $2, %rdi
    call yev_write
    pop %rdi
    call yev_print_i64_err
    lea yev_task_failed_close(%rip), %rsi
    mov ${task_failed_close}, %rdx
    mov $2, %rdi
    call yev_write
    jmp 2f
4:
    lea yev_task_failed_program(%rip), %rsi
    mov ${task_failed_program}, %rdx
    mov $2, %rdi
    call yev_write
    jmp 2f
3:
    mov yev_depth(%rip), %rbx
1:
    cmp $1, %rbx
    jbe 2f
    dec %rbx
    mov %rbx, %rax
    imul $24, %rax
    lea yev_frames(%rip), %rcx
    add %rax, %rcx
    push %rcx
    lea yev_frame_head(%rip), %rsi
    mov ${frame_head}, %rdx
    mov $2, %rdi
    call yev_write
    pop %rcx
    push %rcx
    mov (%rcx), %rsi
    mov 8(%rcx), %rdx
    mov $2, %rdi
    call yev_write
    pop %rcx
    push %rcx
    lea yev_frame_middle(%rip), %rsi
    mov ${frame_middle}, %rdx
    mov $2, %rdi
    call yev_write
    pop %rcx
    mov 16(%rcx), %rdi
    call yev_print_i64_err
    lea yev_frame_tail(%rip), %rsi
    mov ${frame_tail}, %rdx
    mov $2, %rdi
    call yev_write
    jmp 1b
2:
    lea yev_newline(%rip), %rsi
    mov $1, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# fault_subsequence: %rdi is the length of the list, %rsi the first bound asked for and %rdx the
# second. The sentence is the interpreter's, so a stop on either path reads the same (part 16 §16.5).
yev_fault_subsequence:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov %rdx, -24(%rbp)
    lea yev_subsequence_head(%rip), %rsi
    mov ${subsequence_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_print_i64_err
    lea yev_subsequence_middle(%rip), %rsi
    mov ${subsequence_middle}, %rdx
    mov $2, %rdi
    call yev_write
    mov -16(%rbp), %rdi
    call yev_print_i64_err
    lea yev_subsequence_between(%rip), %rsi
    mov ${subsequence_between}, %rdx
    mov $2, %rdi
    call yev_write
    mov -24(%rbp), %rdi
    call yev_print_i64_err
    lea yev_subsequence_tail(%rip), %rsi
    mov ${subsequence_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# fault_at: %rdi is the length of the list, %rsi the position that was read. The sentence is the
# interpreter's, so a stop on either path reads the same (part 16 §16.5).
yev_fault_at:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    lea yev_at_head(%rip), %rsi
    mov ${at_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_print_i64_err
    lea yev_at_middle(%rip), %rsi
    mov ${at_middle}, %rdx
    mov $2, %rdi
    call yev_write
    mov -16(%rbp), %rdi
    call yev_print_i64_err
    lea yev_at_tail(%rip), %rsi
    mov ${at_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# fault_text_byte: %rdi is the length of the text, %rsi the position that was read. The sentence is
# the interpreter's, so a stop on either path reads the same (part 16 §16.5).
yev_fault_text_byte:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    lea yev_text_byte_head(%rip), %rsi
    mov ${text_byte_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_byte_middle(%rip), %rsi
    mov ${text_byte_middle}, %rdx
    mov $2, %rdi
    call yev_write
    mov -16(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_byte_tail(%rip), %rsi
    mov ${text_byte_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# fault_text_slice_range: %rdi is the length of the text, %rsi the first bound and %rdx the second.
# The sentence is the interpreter's, so a stop on either path reads the same (part 16 §16.5).
yev_fault_text_slice_range:
    push %rbp
    mov %rsp, %rbp
    sub $32, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov %rdx, -24(%rbp)
    lea yev_text_slice_head(%rip), %rsi
    mov ${text_slice_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_slice_long(%rip), %rsi
    mov ${text_slice_long}, %rdx
    mov $2, %rdi
    call yev_write
    mov -16(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_slice_to(%rip), %rsi
    mov ${text_slice_to}, %rdx
    mov $2, %rdi
    call yev_write
    mov -24(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_slice_not_one(%rip), %rsi
    mov ${text_slice_not_one}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# fault_text_slice_cut: %rdi is the first bound and %rsi the second. The sentence is the
# interpreter's, so a stop on either path reads the same (part 16 §16.5).
yev_fault_text_slice_cut:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    lea yev_text_slice_cut_head(%rip), %rsi
    mov ${text_slice_cut_head}, %rdx
    mov $2, %rdi
    call yev_write
    mov -8(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_slice_cut_and(%rip), %rsi
    mov ${text_slice_cut_and}, %rdx
    mov $2, %rdi
    call yev_write
    mov -16(%rbp), %rdi
    call yev_print_i64_err
    lea yev_text_slice_cut_tail(%rip), %rsi
    mov ${text_slice_cut_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# print_bool: %rdi is the value.
yev_print_bool:
    push %rbp
    mov %rsp, %rbp
    test %rdi, %rdi
    jz 1f
    lea yev_true(%rip), %rsi
    mov $4, %rdx
    jmp 2f
1:
    lea yev_false(%rip), %rsi
    mov $5, %rdx
2:
    mov $1, %rdi
    call yev_write
    mov %rbp, %rsp
    pop %rbp
    ret

# text_join: %rdi and %rsi are two texts, and the answer in %rax is a new text holding the bytes of
# the first and then the bytes of the second. A text's length is the eight bytes in front of its
# first byte, so the answer is one run in the arena of that header and the two runs, and the
# operands are left as they were. It allocates, so it saves both handles in its own frame first:
# `yev_alloc` reaches %rax, %rcx, %rdx and %rdi, and the second handle is the one it would eat.
# yev_text_grow: append the text in %rsi to the text in %rdi inside the room that text already has,
# when the length after the append still fits its capacity; answer the same handle. Anything else
# goes to `yev_text_join_room`, which copies with room to spare and is always correct. A text's
# capacity is the eight bytes in front of its length, and it is the length itself on every fresh
# allocation - so a literal, a slice, a read and a join without the room entry can never be grown,
# and the room a flagged append leaves is the only room there is.
yev_text_grow:
    mov -8(%rdi), %r8
    mov -16(%rdi), %rcx
    mov -8(%rsi), %r9
    lea (%r8,%r9), %rdx
    cmp %rcx, %rdx
    ja yev_text_join_room
    lea (%rdi,%r8), %r10
    mov yev_text_grows(%rip), %rcx
    inc %rcx
    mov %rcx, yev_text_grows(%rip)
    xor %r11, %r11
yev_text_grow_loop:
    cmp %r9, %r11
    jae yev_text_grow_done
    movzbl (%rsi,%r11), %eax
    mov %al, (%r10,%r11)
    inc %r11
    jmp yev_text_grow_loop
yev_text_grow_done:
    mov %rdx, -8(%rdi)
    mov %rdi, %rax
    ret

yev_text_join:
    push %rbp
    mov %rsp, %rbp
    sub $48, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov -8(%rdi), %r8
    mov -8(%rsi), %r9
    mov %r8, -24(%rbp)
    mov %r9, -32(%rbp)
    mov yev_text_copies(%rip), %rax
    inc %rax
    mov %rax, yev_text_copies(%rip)
    # The capacity is the new length: a text that copied has no room it did not ask for, so the
    # next append on it copies too unless the analysis and the room both say otherwise.
    lea (%r8,%r9), %rcx
    mov %rcx, -40(%rbp)
    mov -40(%rbp), %rdi
    add $16, %rdi
    call yev_alloc
    mov -24(%rbp), %r8
    mov -32(%rbp), %r9
    mov -40(%rbp), %rcx
    mov %rcx, (%rax)
    lea (%r8,%r9), %rcx
    mov %rcx, 8(%rax)
    lea 16(%rax), %rdx
    mov -8(%rbp), %rsi
    xor %rcx, %rcx
yev_text_join_first:
    cmp %r8, %rcx
    jae yev_text_join_second
    movzbl (%rsi,%rcx), %edi
    mov %dil, (%rdx,%rcx)
    add $1, %rcx
    jmp yev_text_join_first
yev_text_join_second:
    mov -16(%rbp), %rsi
    xor %rcx, %rcx
yev_text_join_second_loop:
    cmp %r9, %rcx
    jae yev_text_join_done
    movzbl (%rsi,%rcx), %edi
    lea (%r8,%rcx), %r10
    mov %dil, (%rdx,%r10)
    add $1, %rcx
    jmp yev_text_join_second_loop
yev_text_join_done:
    lea 16(%rax), %rax
    mov %rbp, %rsp
    pop %rbp
    ret

# The same join with room to spare, which is what an append the analysis proved makes when the
# text it is on has none: the capacity it leaves is twice the new length. The comment and the
# `.globl` are what mark this label as a routine rather than a jump target inside the one above
# it: without them the two share one FDE and the unwind rows of the second are read off the
# first's frame, which is a wrong answer at every address in it (`compiler/tests/cli.rs`).
yev_text_join_room:
    push %rbp
    mov %rsp, %rbp
    sub $48, %rsp
    mov %rdi, -8(%rbp)
    mov %rsi, -16(%rbp)
    mov -8(%rdi), %r8
    mov -8(%rsi), %r9
    mov %r8, -24(%rbp)
    mov %r9, -32(%rbp)
    mov yev_text_copies(%rip), %rax
    inc %rax
    mov %rax, yev_text_copies(%rip)
    # Twice the new length: an append the analysis proved leaves room, so a run of appends to
    # this text copies once and then grows inside what it was given.
    lea (%r8,%r9), %rcx
    add %rcx, %rcx
    mov %rcx, -40(%rbp)
    mov -40(%rbp), %rdi
    add $16, %rdi
    call yev_alloc
    mov -24(%rbp), %r8
    mov -32(%rbp), %r9
    mov -40(%rbp), %rcx
    mov %rcx, (%rax)
    lea (%r8,%r9), %rcx
    mov %rcx, 8(%rax)
    lea 16(%rax), %rdx
    mov -8(%rbp), %rsi
    xor %rcx, %rcx
yev_text_join_room_first:
    cmp %r8, %rcx
    jae yev_text_join_room_second
    movzbl (%rsi,%rcx), %edi
    mov %dil, (%rdx,%rcx)
    add $1, %rcx
    jmp yev_text_join_room_first
yev_text_join_room_second:
    mov -16(%rbp), %rsi
    xor %rcx, %rcx
yev_text_join_room_second_loop:
    cmp %r9, %rcx
    jae yev_text_join_room_done
    movzbl (%rsi,%rcx), %edi
    lea (%r8,%rcx), %r10
    mov %dil, (%rdx,%r10)
    add $1, %rcx
    jmp yev_text_join_room_second_loop
yev_text_join_room_done:
    lea 16(%rax), %rax
    mov %rbp, %rsp
    pop %rbp
    ret

# text_equal: %rdi and %rsi are two handles, and the answer is 1 in %al when the bytes agree.
yev_text_equal:
    mov -8(%rdi), %rcx
    mov -8(%rsi), %rdx
    cmp %rdx, %rcx
    jne 9f
    xor %r8, %r8
1:
    cmp %rcx, %r8
    je 8f
    movzbl (%rdi,%r8), %eax
    movzbl (%rsi,%r8), %r9d
    cmp %r9d, %eax
    jne 9f
    add $1, %r8
    jmp 1b
8:
    mov $1, %al
    ret
9:
    xor %eax, %eax
    ret

yev_fault_division:
    lea yev_division(%rip), %rsi
    mov ${division}, %rdx
    jmp yev_fault
yev_fault_remainder:
    lea yev_remainder_by_zero(%rip), %rsi
    mov ${remainder}, %rdx
    jmp yev_fault
yev_fault_overflow:
    lea yev_overflow(%rip), %rsi
    mov ${overflow}, %rdx
    jmp yev_fault
yev_fault:
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# ---- a Float64 written out: the shortest decimal that reads back as the value ----
#
# The rule is part 07 §7.1, and `compiler/src/float_text.rs` is the same algorithm in the
# interpreter: the shortest decimal inside the interval that reads back as this value, positional,
# no exponent, no trailing `.0`, and `-0.0` written as `0`. Every double is `m * 2^e`, so its
# expansion terminates and is exact, and the two midpoints that bound the interval are exact the
# same way. Nothing here is approximate and nothing is transcribed from another implementation.

# decimal: %rdi = m, %esi = e, %rdx = limb buffer, %rcx = digit buffer.
# Answers %rax = digit count and %r11 = point, so that the value is `0.<digits> * 10^point`.
yev_ft_decimal:
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rdi, %r12
    mov %esi, %r13d
    mov %rdx, %r14
    mov %rcx, %r15
    mov %r14, %rdi
    xor %eax, %eax
    mov $64, %ecx
    rep stosq
    mov %r12d, (%r14)
    mov %r12, %rax
    shr $32, %rax
    mov %eax, 4(%r14)
    mov $2, %ebx
    test %r13d, %r13d
    js yev_ft_dec_mul5
    jz yev_ft_dec_digits
    mov %r13d, %r8d
    mov %r8d, %eax
    shr $5, %eax
    and $31, %r8d
    test %eax, %eax
    jz yev_ft_dec_bits
    lea (%rbx,%rax), %r9
    mov %r9, %rbx
    mov %rbx, %r10
yev_ft_dec_lsl:
    dec %r10
    cmp %rax, %r10
    jb yev_ft_dec_lsl_zero
    mov %r10, %r11
    sub %rax, %r11
    mov (%r14,%r11,4), %edx
    mov %edx, (%r14,%r10,4)
    jmp yev_ft_dec_lsl
yev_ft_dec_lsl_zero:
    xor %r10, %r10
yev_ft_dec_lslz:
    cmp %rax, %r10
    jae yev_ft_dec_bits
    movl $0, (%r14,%r10,4)
    inc %r10
    jmp yev_ft_dec_lslz
yev_ft_dec_bits:
    test %r8d, %r8d
    jz yev_ft_dec_digits
    xor %r10, %r10
    xor %r11d, %r11d
yev_ft_dec_bs:
    cmp %rbx, %r10
    jae yev_ft_dec_bs_end
    mov (%r14,%r10,4), %eax
    mov %eax, %edx
    mov %r8d, %ecx
    shl %cl, %edx
    or %r11d, %edx
    mov %edx, (%r14,%r10,4)
    mov $32, %ecx
    sub %r8d, %ecx
    mov %eax, %r11d
    shr %cl, %r11d
    inc %r10
    jmp yev_ft_dec_bs
yev_ft_dec_bs_end:
    test %r11d, %r11d
    jz yev_ft_dec_digits
    mov %r11d, (%r14,%rbx,4)
    inc %rbx
    jmp yev_ft_dec_digits
yev_ft_dec_mul5:
    mov %r13d, %ecx
    neg %ecx
yev_ft_dec_m5:
    test %ecx, %ecx
    jz yev_ft_dec_digits
    push %rcx
    xor %r10, %r10
    xor %r11, %r11
yev_ft_dec_m5i:
    cmp %rbx, %r10
    jae yev_ft_dec_m5e
    mov (%r14,%r10,4), %eax
    imul $5, %rax, %rax
    add %r11, %rax
    mov %eax, (%r14,%r10,4)
    shr $32, %rax
    mov %rax, %r11
    inc %r10
    jmp yev_ft_dec_m5i
yev_ft_dec_m5e:
    test %r11, %r11
    jz yev_ft_dec_m5c
    mov %r11d, (%r14,%rbx,4)
    inc %rbx
yev_ft_dec_m5c:
    pop %rcx
    dec %ecx
    jmp yev_ft_dec_m5
yev_ft_dec_digits:
    lea 800(%r15), %r9
    xor %r10d, %r10d
yev_ft_dec_chunk:
    xor %r11, %r11
    mov %rbx, %r8
    mov $1000000000, %rsi
yev_ft_dec_div:
    dec %r8
    mov %r11, %rax
    shl $32, %rax
    mov (%r14,%r8,4), %edx
    or %rdx, %rax
    xor %edx, %edx
    div %rsi
    mov %eax, (%r14,%r8,4)
    mov %rdx, %r11
    test %r8, %r8
    jnz yev_ft_dec_div
yev_ft_dec_trim:
    cmp $1, %rbx
    jbe yev_ft_dec_emit
    mov -4(%r14,%rbx,4), %eax
    test %eax, %eax
    jnz yev_ft_dec_emit
    dec %rbx
    jmp yev_ft_dec_trim
yev_ft_dec_emit:
    mov $9, %r8d
yev_ft_dec_dig:
    mov %r11, %rax
    xor %edx, %edx
    mov $10, %rsi
    div %rsi
    mov %rax, %r11
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    inc %r10
    dec %r8d
    jnz yev_ft_dec_dig
    xor %r8, %r8
yev_ft_dec_zero_check:
    cmp %rbx, %r8
    jae yev_ft_dec_strip
    cmpl $0, (%r14,%r8,4)
    jne yev_ft_dec_chunk
    inc %r8
    jmp yev_ft_dec_zero_check
yev_ft_dec_strip:
    xor %r8, %r8
yev_ft_dec_strip_loop:
    cmp %r10, %r8
    jae yev_ft_dec_copy
    cmpb $48, (%r9,%r8)
    jne yev_ft_dec_copy
    inc %r8
    jmp yev_ft_dec_strip_loop
yev_ft_dec_copy:
    mov %r10, %rcx
    sub %r8, %rcx
    xor %eax, %eax
yev_ft_dec_cp:
    cmp %rcx, %rax
    jae yev_ft_dec_finish
    mov (%r9,%r8), %dl
    mov %dl, (%r15,%rax)
    inc %r8
    inc %rax
    jmp yev_ft_dec_cp
yev_ft_dec_finish:
    mov %rcx, %rax
    mov %eax, %r11d
    test %r13d, %r13d
    jns yev_ft_dec_ret
    add %r13d, %r11d
yev_ft_dec_ret:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    ret

# compare: %rdi and %rsi are one decimal's digits and length, %edx its point; %rcx and %r8 the
# other's, %r9d its point. Answers -1, 0 or 1 in %rax.
yev_ft_compare:
    cmp %r9d, %edx
    jl yev_ft_cmp_less
    jg yev_ft_cmp_more
    xor %r10, %r10
yev_ft_cmp_loop:
    mov $48, %eax
    cmp %rsi, %r10
    jae yev_ft_cmp_left
    movzbl (%rdi,%r10), %eax
yev_ft_cmp_left:
    mov $48, %r11d
    cmp %r8, %r10
    jae yev_ft_cmp_right
    movzbl (%rcx,%r10), %r11d
yev_ft_cmp_right:
    cmp %r11d, %eax
    jb yev_ft_cmp_less
    ja yev_ft_cmp_more
    cmp %rsi, %r10
    jb yev_ft_cmp_next
    cmp %r8, %r10
    jae yev_ft_cmp_equal
yev_ft_cmp_next:
    inc %r10
    jmp yev_ft_cmp_loop
yev_ft_cmp_less:
    mov $-1, %rax
    ret
yev_ft_cmp_more:
    mov $1, %rax
    ret
yev_ft_cmp_equal:
    xor %eax, %eax
    ret

# inside: %rdi and %rsi are a candidate's digits and length, %edx its point. Answers 1 in %al when
# the candidate reads back as the value, whose interval is in yev_ft_low/high and yev_ft_inclusive.
yev_ft_inside:
    push %rbx
    push %r12
    push %r13
    mov %rdi, %rbx
    mov %rsi, %r12
    mov %edx, %r13d
    lea yev_ft_db(%rip), %rcx
    mov yev_ft_low_len(%rip), %r8
    mov yev_ft_low_point(%rip), %r9d
    call yev_ft_compare
    test %rax, %rax
    js yev_ft_inside_no
    jg yev_ft_inside_high
    cmpl $0, yev_ft_inclusive(%rip)
    je yev_ft_inside_no
yev_ft_inside_high:
    mov %rbx, %rdi
    mov %r12, %rsi
    mov %r13d, %edx
    lea yev_ft_dc(%rip), %rcx
    mov yev_ft_high_len(%rip), %r8
    mov yev_ft_high_point(%rip), %r9d
    call yev_ft_compare
    test %rax, %rax
    jg yev_ft_inside_no
    jl yev_ft_inside_yes
    cmpl $0, yev_ft_inclusive(%rip)
    je yev_ft_inside_no
yev_ft_inside_yes:
    mov $1, %eax
    jmp yev_ft_inside_done
yev_ft_inside_no:
    xor %eax, %eax
yev_ft_inside_done:
    pop %r13
    pop %r12
    pop %rbx
    ret

# equal: two maps, or two sets, hold the same entries.
#
# %rdi and %rsi are the two handles, %rdx the key's slots, %rcx the value's slots, %r8 the key's
# kind (0 Int64, 1 Bool, 2 String) and %r9 the value's kind, with 3 meaning there is no value to
# compare, which is how a set is compared. The answer is 1 in %al when every entry of the first is
# in the second with the same value, and the counts agree: a map is compared by what it holds and
# not by the order it keeps (part 07 YEV-TYPE-13, part 10 §10.3).
yev_map_equal:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    sub $32, %rsp
    mov %rdi, %r12
    mov %rsi, %r13
    mov %rdx, %r14
    mov %rcx, %r15
    mov %r8, -8(%rbp)
    mov %r9, -16(%rbp)
    mov (%r12), %rax
    cmp (%r13), %rax
    jne yev_me_no
    xor %rbx, %rbx
yev_me_entry:
    mov (%r12), %rax
    cmp %rax, %rbx
    jae yev_me_yes
    lea (%r14,%r15), %rax
    imul %rbx, %rax
    lea 8(%r12,%rax,8), %rsi
    mov %r13, %rdi
    mov %r14, %rdx
    mov %r15, %rcx
    mov -8(%rbp), %r8
    call yev_map_find
    cmp $-1, %rax
    je yev_me_no
    cmpq $3, -16(%rbp)
    je yev_me_next
    mov %rax, %rdx
    lea (%r14,%r15), %rax
    imul %rbx, %rax
    lea 8(%r12,%rax,8), %rcx
    lea (%rcx,%r14,8), %rdi
    lea (%r14,%r15), %rax
    imul %rdx, %rax
    lea 8(%r13,%rax,8), %rcx
    lea (%rcx,%r14,8), %rsi
    cmpq $2, -16(%rbp)
    je yev_me_text
    mov (%rdi), %rax
    cmp (%rsi), %rax
    jne yev_me_no
    jmp yev_me_next
yev_me_text:
    mov (%rdi), %rdi
    mov (%rsi), %rsi
    call yev_text_equal
    test %al, %al
    jz yev_me_no
yev_me_next:
    inc %rbx
    jmp yev_me_entry
yev_me_yes:
    mov $1, %eax
    jmp yev_me_done
yev_me_no:
    xor %eax, %eax
yev_me_done:
    add $32, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    mov %rbp, %rsp
    pop %rbp
    ret

# fault_convert: %rdi is the bits of the value that does not fit an `Int64`. The sentence is the
# interpreter's, and the value's own text in the middle of it is the formatter's, written to the
# error stream (part 07 §7.1).
yev_fault_convert:
    push %rbp
    mov %rsp, %rbp
    sub $16, %rsp
    mov %rdi, -8(%rbp)
    lea yev_float_range_head(%rip), %rsi
    mov $27, %rdx
    mov $2, %rdi
    call yev_write
    movq $2, yev_ft_stream(%rip)
    mov -8(%rbp), %rdi
    call yev_print_float
    lea yev_convert_tail(%rip), %rsi
    mov ${convert_tail}, %rdx
    mov $2, %rdi
    call yev_write
    mov ${exit}, %rax
    mov $1, %rdi
    syscall

# print_float: %rdi is the value's bits, and the text is the interpreter's (part 07 §7.1).
yev_print_float:
    push %rbp
    mov %rsp, %rbp
    push %rbx
    push %r12
    push %r13
    push %r14
    push %r15
    sub $128, %rsp
    mov %rdi, %rax
    mov %rax, %rcx
    shr $63, %rcx
    mov %rcx, -48(%rbp)
    mov %rax, %rdx
    shr $52, %rdx
    mov $2047, %ecx
    and %rcx, %rdx
    mov %rdx, -64(%rbp)
    movabs $4503599627370495, %rcx
    mov %rax, %r8
    and %rcx, %r8
    mov %r8, -56(%rbp)
    test %rdx, %rdx
    jnz yev_pf_nonzero
    test %r8, %r8
    jnz yev_pf_nonzero
    cmpq $0, yev_ft_answer(%rip)
    jne yev_pf_zero_text
    lea yev_ft_zero(%rip), %rsi
    mov $1, %edx
    mov $1, %edi
    call yev_write
    jmp yev_pf_done
yev_pf_zero_text:
    # A text answers the zero the way the comparison writes it: a point and a zero after it.
    lea yev_ft_text(%rip), %rdi
    xor %r15, %r15
    cmpq $0, -48(%rbp)
    je yev_pf_zero_plain
    movb $45, (%rdi)
    inc %r15
yev_pf_zero_plain:
    movb $48, (%rdi,%r15)
    inc %r15
    movb $46, (%rdi,%r15)
    inc %r15
    movb $48, (%rdi,%r15)
    inc %r15
    jmp yev_pf_answer
yev_pf_nonzero:
    mov -64(%rbp), %rdx
    test %rdx, %rdx
    jnz yev_pf_normal
    mov -56(%rbp), %r12
    mov $-1074, %r13d
    jmp yev_pf_have
yev_pf_normal:
    mov -56(%rbp), %r12
    movabs $4503599627370496, %rcx
    or %rcx, %r12
    mov -64(%rbp), %rax
    lea -1075(%rax), %r13d
yev_pf_have:
    mov %r12, -80(%rbp)
    mov %r13d, -84(%rbp)
    mov %r12, %rax
    and $1, %eax
    xor $1, %eax
    mov %eax, yev_ft_inclusive(%rip)
    mov %r12, %rdi
    mov %r13d, %esi
    lea yev_ft_limbs(%rip), %rdx
    lea yev_ft_da(%rip), %rcx
    call yev_ft_decimal
    mov %rax, -72(%rbp)
    mov %r11d, -76(%rbp)
    mov -56(%rbp), %rax
    test %rax, %rax
    jnz yev_pf_low_normal
    cmpl $1, -64(%rbp)
    jle yev_pf_low_normal
    mov %r12, %rdi
    add %rdi, %rdi
    add %rdi, %rdi
    dec %rdi
    mov %r13d, %esi
    sub $2, %esi
    jmp yev_pf_low_go
yev_pf_low_normal:
    lea (%r12,%r12), %rdi
    dec %rdi
    mov %r13d, %esi
    dec %esi
yev_pf_low_go:
    lea yev_ft_limbs(%rip), %rdx
    lea yev_ft_db(%rip), %rcx
    call yev_ft_decimal
    mov %rax, yev_ft_low_len(%rip)
    mov %r11d, yev_ft_low_point(%rip)
    lea (%r12,%r12), %rdi
    inc %rdi
    mov %r13d, %esi
    dec %esi
    lea yev_ft_limbs(%rip), %rdx
    lea yev_ft_dc(%rip), %rcx
    call yev_ft_decimal
    mov %rax, yev_ft_high_len(%rip)
    mov %r11d, yev_ft_high_point(%rip)
    mov $1, %r14d
yev_pf_search:
    cmp $17, %r14d
    ja yev_pf_last
    lea yev_ft_da(%rip), %r10
    lea yev_ft_out(%rip), %r11
    mov -72(%rbp), %r9
    xor %r8, %r8
yev_pf_fill:
    cmp %r14, %r8
    jae yev_pf_filled
    mov $48, %eax
    cmp %r9, %r8
    jae yev_pf_fill_store
    movzbl (%r10,%r8), %eax
yev_pf_fill_store:
    mov %al, (%r11,%r8)
    inc %r8
    jmp yev_pf_fill
yev_pf_filled:
    lea yev_ft_out(%rip), %rdi
    mov %r14, %rsi
    mov -76(%rbp), %edx
    call yev_ft_inside
    mov %eax, -88(%rbp)
    lea yev_ft_out(%rip), %rdi
    lea yev_ft_up(%rip), %rsi
    mov %r14, %rcx
    xor %r8, %r8
yev_pf_copy_up:
    cmp %rcx, %r8
    jae yev_pf_copied
    mov (%rdi,%r8), %al
    mov %al, (%rsi,%r8)
    inc %r8
    jmp yev_pf_copy_up
yev_pf_copied:
    mov %r14, %r8
    lea yev_ft_up(%rip), %rsi
    mov -76(%rbp), %r9d
yev_pf_carry:
    test %r8, %r8
    jz yev_pf_carry_new
    dec %r8
    cmpb $57, (%rsi,%r8)
    jne yev_pf_carry_plain
    movb $48, (%rsi,%r8)
    jmp yev_pf_carry
yev_pf_carry_plain:
    incb (%rsi,%r8)
    jmp yev_pf_up_inside
yev_pf_carry_new:
    lea yev_ft_up(%rip), %rsi
    movb $49, (%rsi)
    inc %r9d
    mov %r9d, -92(%rbp)
    mov %r9d, %edx
    jmp yev_pf_up_check
yev_pf_up_inside:
    mov %r9d, -92(%rbp)
    mov %r9d, %edx
yev_pf_up_check:
    lea yev_ft_up(%rip), %rdi
    mov %r14, %rsi
    mov -92(%rbp), %edx
    call yev_ft_inside
    mov %eax, -96(%rbp)
    mov -88(%rbp), %eax
    mov -96(%rbp), %ecx
    test %eax, %eax
    jz yev_pf_only_up
    test %ecx, %ecx
    jz yev_pf_take_down
    mov -72(%rbp), %r9
    cmp %r9, %r14
    jae yev_pf_take_down
    lea yev_ft_da(%rip), %r10
    movzbl (%r10,%r14), %eax
    cmp $53, %eax
    jb yev_pf_take_down
    jmp yev_pf_take_up
yev_pf_only_up:
    test %ecx, %ecx
    jz yev_pf_next
yev_pf_take_up:
    movl $1, -100(%rbp)
    jmp yev_pf_render
yev_pf_take_down:
    movl $0, -100(%rbp)
    jmp yev_pf_render
yev_pf_next:
    inc %r14d
    jmp yev_pf_search
yev_pf_last:
    movl $1, -100(%rbp)
    mov $17, %r14d
    jmp yev_pf_render
yev_pf_render:
    lea yev_ft_text(%rip), %rdi
    xor %r15, %r15
    cmpq $0, -48(%rbp)
    je yev_pf_no_sign
    movb $45, (%rdi)
    inc %r15
yev_pf_no_sign:
    cmpl $0, -100(%rbp)
    je yev_pf_down_digits
    lea yev_ft_up(%rip), %r10
    mov -92(%rbp), %ebx
    jmp yev_pf_have_digits
yev_pf_down_digits:
    lea yev_ft_out(%rip), %r10
    mov -76(%rbp), %ebx
yev_pf_have_digits:
    cmpq $2, yev_ft_answer(%rip)
    je yev_pf_exponent_form
    test %ebx, %ebx
    jg yev_pf_point_positive
    movb $48, (%rdi,%r15)
    inc %r15
    movb $46, (%rdi,%r15)
    inc %r15
    mov %ebx, %ecx
    neg %ecx
    xor %r8, %r8
yev_pf_zero_pad:
    cmp %ecx, %r8d
    jae yev_pf_after_zero_pad
    movb $48, (%rdi,%r15)
    inc %r15
    inc %r8d
    jmp yev_pf_zero_pad
yev_pf_after_zero_pad:
    xor %r8, %r8
yev_pf_frac_digits:
    cmp %r14, %r8
    jae yev_pf_written
    mov (%r10,%r8), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r8
    jmp yev_pf_frac_digits
yev_pf_point_positive:
    cmp %r14, %rbx
    jl yev_pf_split
    xor %r8, %r8
yev_pf_whole_digits:
    cmp %r14, %r8
    jae yev_pf_whole_pad
    mov (%r10,%r8), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r8
    jmp yev_pf_whole_digits
yev_pf_whole_pad:
    mov %ebx, %ecx
    sub %r14d, %ecx
    xor %r8, %r8
yev_pf_whole_zeros:
    cmp %ecx, %r8d
    jae yev_pf_written
    movb $48, (%rdi,%r15)
    inc %r15
    inc %r8d
    jmp yev_pf_whole_zeros
yev_pf_split:
    xor %r8, %r8
yev_pf_split_whole:
    cmp %rbx, %r8
    jae yev_pf_split_point
    mov (%r10,%r8), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r8
    jmp yev_pf_split_whole
yev_pf_split_point:
    movb $46, (%rdi,%r15)
    inc %r15
yev_pf_split_frac:
    cmp %r14, %r8
    jae yev_pf_written
    mov (%r10,%r8), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r8
    jmp yev_pf_split_frac
yev_pf_written:
    cmpq $0, yev_ft_answer(%rip)
    jne yev_pf_answer
    lea yev_ft_text(%rip), %rsi
    mov %r15, %rdx
    mov yev_ft_stream(%rip), %rdi
    call yev_write
    jmp yev_pf_done
yev_pf_exponent_form:
    # One digit before the point and the rest after it, then the exponent: the digits are the same
    # shortest digits the plain form holds, and only where the point falls changes.
    mov (%r10), %al
    mov %al, (%rdi,%r15)
    inc %r15
    cmp $1, %r14
    jle yev_pf_exponent_mark
    movb $46, (%rdi,%r15)
    inc %r15
    mov $1, %r8
yev_pf_exponent_rest:
    cmp %r14, %r8
    jae yev_pf_exponent_mark
    mov (%r10,%r8), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r8
    jmp yev_pf_exponent_rest
yev_pf_exponent_mark:
    movb $101, (%rdi,%r15)
    inc %r15
    # The point is a 32-bit quantity the formatter keeps in `%ebx`, and a negative one read as 64
    # bits is a large positive: the exponent is worked out in the width the point has.
    mov %ebx, %eax
    dec %eax
    test %eax, %eax
    jns yev_pf_exponent_abs
    movb $45, (%rdi,%r15)
    inc %r15
    neg %eax
yev_pf_exponent_abs:
    lea -1(%rbp), %rsi
    mov %rsi, %r9
    mov $10, %rcx
yev_pf_exponent_digits:
    xor %rdx, %rdx
    div %rcx
    add $48, %dl
    dec %r9
    mov %dl, (%r9)
    test %rax, %rax
    jnz yev_pf_exponent_digits
yev_pf_exponent_copy:
    cmp %rsi, %r9
    jae yev_pf_answer_alloc
    mov (%r9), %al
    mov %al, (%rdi,%r15)
    inc %r15
    inc %r9
    jmp yev_pf_exponent_copy

yev_pf_answer:
    # The text the formatter built is the answer, with a point and a zero on an integral value: the
    # form the comparison stands on keeps the point that `print` drops (part 20 §20.2).
    lea yev_ft_text(%rip), %rdi
    xor %rcx, %rcx
yev_pf_scan_point:
    cmp %r15, %rcx
    jae yev_pf_append_point
    cmpb $46, (%rdi,%rcx)
    je yev_pf_answer_copy
    inc %rcx
    jmp yev_pf_scan_point
yev_pf_append_point:
    movb $46, (%rdi,%r15)
    inc %r15
    movb $48, (%rdi,%r15)
    inc %r15
yev_pf_answer_copy:
yev_pf_answer_alloc:
    lea 16(%r15), %rdi
    call yev_alloc
    mov %r15, (%rax)
    mov %r15, 8(%rax)
    lea 16(%rax), %rdi
    lea yev_ft_text(%rip), %rsi
    mov %r15, %rcx
yev_pf_answer_loop:
    test %rcx, %rcx
    jz yev_pf_answer_done
    movzbl (%rsi), %edx
    mov %dl, (%rdi)
    inc %rsi
    inc %rdi
    dec %rcx
    jmp yev_pf_answer_loop
yev_pf_answer_done:
    add $16, %rax
    jmp yev_pf_done
yev_pf_done:
    add $128, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbx
    mov %rbp, %rsp
    pop %rbp
    ret

"#,
        division = DIVISION.len(),
        remainder = REMAINDER_BY_ZERO.len(),
        overflow = OVERFLOW.len(),
        arena = arena_bytes(),
        memory = MEMORY.len(),
        memory_of = MEMORY_OF.len(),
        memory_size = arena_bytes().to_string().len(),
        memory_asked = MEMORY_ASKED.len(),
        float_head = FLOAT_RANGE_HEAD.len(),
        convert_tail = CONVERT_TAIL.len(),
        float_tail = FLOAT_RANGE_TAIL.len(),
        frame_head = FRAME_HEAD.len(),
        frame_middle = FRAME_MIDDLE.len(),
        frame_tail = FRAME_TAIL.len(),
        subsequence_head = SUBSEQUENCE_HEAD.len(),
        subsequence_middle = SUBSEQUENCE_MIDDLE.len(),
        subsequence_between = SUBSEQUENCE_BETWEEN.len(),
        subsequence_tail = SUBSEQUENCE_TAIL.len(),
        at_head = AT_HEAD.len(),
        at_middle = AT_MIDDLE.len(),
        at_tail = AT_TAIL.len(),
        text_byte_head = TEXT_BYTE_HEAD.len(),
        text_byte_middle = TEXT_BYTE_MIDDLE.len(),
        text_byte_tail = TEXT_BYTE_TAIL.len(),
        text_slice_head = TEXT_SLICE_HEAD.len(),
        text_slice_long = TEXT_SLICE_LONG.len(),
        text_slice_to = TEXT_SLICE_TO.len(),
        text_slice_not_one = TEXT_SLICE_NOT_ONE.len(),
        text_slice_cut_head = TEXT_SLICE_CUT_HEAD.len(),
        text_slice_cut_and = TEXT_SLICE_CUT_AND.len(),
        text_slice_cut_tail = TEXT_SLICE_CUT_TAIL.len(),
        read_limit = READ_LIMIT,
        file_size = FILE_SIZE.len(),
        no_file_room = NO_ROOM.len(),
        task_failed_head = TASK_FAILED_HEAD.len(),
        task_failed_parent = TASK_FAILED_PARENT.len(),
        task_failed_program = TASK_FAILED_PROGRAM.len(),
        task_failed_close = TASK_FAILED_CLOSE.len(),
        cannot_open_head = CANNOT_OPEN_HEAD.len(),
        cannot_write_head = CANNOT_WRITE_HEAD.len(),
        hold = HOLD.len(),
        open_cause = OPEN_CAUSE.len(),
        no_place = NO_TABLE_ROOM.len(),
        table_entries = TABLE_ENTRIES,
        read_only_head = READ_ONLY_HEAD.len(),
        read_only_tail = READ_ONLY_TAIL.len(),
        byte_range_head = BYTE_RANGE_HEAD.len(),
        byte_range_tail = BYTE_RANGE_TAIL.len(),
        chunk = WRITE_CHUNK,
        unknown_errno = UNKNOWN_ERRNO_HEAD.len(),
        errno_head = ERRNO_HEAD.len(),
        errno_tail = ERRNO_TAIL.len(),
        cause_dispatch = open_cause_dispatch
    ));
    // The length of the message a full queue stops with, resolved here because the routine is
    // written as one string and a length is not a label the assembler could take from a name.
    let out = out.replace("${TASK_ROOM_LEN}", &format!("${}", TASK_ROOM.len()));
    let out = out.replace(
        "${TASK_ROOM_SPAWN_LEN}",
        &format!("${}", TASK_ROOM_SPAWN.len()),
    );
    let out = out.replace(
        "${TASK_ROOM_CLOSE_LEN}",
        &format!("${}", TASK_ROOM_CLOSE.len()),
    );
    let out = out.replace("${TASKS}", &format!("${TASKS}"));
    // The drain's dispatch, one compare and one direct call per function a task can start: the
    // compiler's own assembler has no indirect call, so the chain is written out rather than
    // looked up in a table of addresses.
    let mut dispatch = String::new();
    let mut callers = String::new();
    for (site, name) in spawnable(module).iter().enumerate() {
        dispatch.push_str(&format!(
            "    cmp ${site}, %r14\n    je yev_task_run_{site}\n"
        ));
        callers.push_str(&format!(
            "yev_task_run_{site}:\n    call {}\n    jmp yev_drain_after\n",
            label(name)
        ));
    }
    out.replace("{dispatch}", &dispatch)
        .replace("{callers}", callers.trim_end())
        .replace("@@BREAK_HOOKS@@", hooks)
        .replace("@@WATCH_HOOKS@@", watches)
        .replace("@@WATCH_WORDS@@", watch_words)
}

#[cfg(test)]
mod emission {
    //! Every shape the emitter can write, emitted once, and every line it writes parsed by the
    //! compiler's own encoder.
    //!
    //! The corpus walk in `yir::emission_coverage` holds that the lines real programs produce parse.
    //! This holds the other half: that every shape the emitter can produce parses, whether or not a
    //! program reaches it. `Inst::Not` writes `xor $1, %rax`, which no corpus program produced, and
    //! the encoder refused it for a release.
    //!
    //! A sample carries the types its operands have, because the emitter reads them: `Bin` on a
    //! `Float64` writes a different mnemonic from `Bin` on an `Int64`, and a set instruction reads
    //! the type of the value it is given. One shared type list made thirteen samples refuse on the
    //! first cut of this test, and the refusals were counted as coverage.
    use super::*;
    use crate::yir::{Block, BlockId, EnumDef, StructDef};

    fn t(types: &[Type]) -> Vec<Type> {
        types.to_vec()
    }

    /// One sample of every variant, with the types its operands have. The compiler forces the list
    /// to be complete: the generated `match` has an arm per variant and no catch-all, and both the
    /// samples and that match come from this one list, so a variant cannot be in one and not the
    /// other.
    macro_rules! every_variant {
        ($($variant:ident => ($sample:expr, $types:expr)),* $(,)?) => {
            fn samples() -> Vec<(Inst, Vec<Type>)> {
                let mut samples: Vec<(Inst, Vec<Type>)> = vec![$(($sample, $types)),*];
                samples.extend(shapes());
                samples
            }

            fn every_variant_is_listed(inst: &Inst) {
                match inst {
                    $(Inst::$variant { .. } => {}),*
                }
            }
        };
    }

    /// The shapes one variant takes: `Bin` picks its mnemonic from the operator and the type, so the
    /// float spellings need their own samples with a `Float64` at the same slots.
    fn shapes() -> Vec<(Inst, Vec<Type>)> {
        let mut shapes = Vec::new();
        for op in [Op::Add, Op::Sub, Op::Mul, Op::Div] {
            shapes.push((
                Inst::Bin {
                    in_place: false,
                    dst: ValueId(0),
                    op,
                    lhs: ValueId(0),
                    rhs: ValueId(1),
                },
                t(&[Type::F64, Type::F64]),
            ));
        }
        for op in [Op::Eq, Op::Lt, Op::Le] {
            shapes.push((
                Inst::Bin {
                    in_place: false,
                    dst: ValueId(0),
                    op,
                    lhs: ValueId(0),
                    rhs: ValueId(1),
                },
                t(&[Type::F64, Type::F64]),
            ));
        }
        // A call whose argument takes more than one slot: the emitter pushes one `mov` and one `push`
        // per slot, so an argument of two slots is a different shape from an argument of one.
        shapes.push((
            Inst::Call {
                dst: ValueId(0),
                function: "g".to_string(),
                args: vec![ValueId(1)],
                offset: 0,
                line: 1,
            },
            t(&[Type::I64, Type::Struct("S".to_string())]),
        ));
        // `Convert` has two bodies: an integer to a float is one instruction, a float to an integer
        // is a range check that can stop the run.
        shapes.push((
            Inst::Convert {
                dst: ValueId(0),
                value: ValueId(1),
                to: Type::I64,
            },
            t(&[Type::I64, Type::F64]),
        ));
        // `Print` picks its routine from the type of the value, so a `Bool`, a `Float64` and a
        // `String` are three more shapes.
        for printed in [Type::Bool, Type::F64, Type::String] {
            shapes.push((
                Inst::Print {
                    values: vec![ValueId(0)],
                },
                t(&[printed]),
            ));
        }
        // A print of two values: the emitter writes the space between them, so a one-value
        // sample leaves that call unwritten while the record says every shape is covered.
        shapes.push((
            Inst::Print {
                values: vec![ValueId(0), ValueId(1)],
            },
            t(&[Type::I64, Type::I64]),
        ));
        // A case that is not the first of its enum: the emitter reads the index out of the type, so
        // case `B` is the shape that would be wrong if the index came from the declaration order
        // rather than from the case's name.
        shapes.push((
            Inst::IsCase {
                dst: ValueId(0),
                value: ValueId(1),
                case: "B".to_string(),
            },
            t(&[Type::Bool, Type::Enum("E".to_string())]),
        ));
        shapes.push((
            Inst::Case {
                dst: ValueId(0),
                enumeration: "E".to_string(),
                case: "B".to_string(),
                fields: vec![ValueId(1)],
            },
            t(&[Type::Enum("E".to_string()), Type::I64]),
        ));
        shapes
    }

    every_variant! {
        Const => (Inst::Const { dst: ValueId(0), value: Constant::Int(5) }, t(&[Type::I64])),
        Bin => (Inst::Bin { in_place: false, dst: ValueId(0), op: Op::Add, lhs: ValueId(0), rhs: ValueId(1) }, t(&[Type::I64, Type::I64])),
        Param => (Inst::Param { dst: ValueId(0), index: 0 }, t(&[Type::I64])),
        Call => (Inst::Call { dst: ValueId(0), function: "f".to_string(), args: vec![ValueId(1)], offset: 0, line: 1 }, t(&[Type::I64, Type::I64])),
        Spawn => (Inst::Spawn { dst: ValueId(0), function: "f".to_string(), offset: 0, line: 1 }, t(&[Type::I64])),
        Join => (Inst::Join { value: ValueId(0) }, t(&[Type::I64])),
        Print => (Inst::Print { values: vec![ValueId(0)] }, t(&[Type::I64])),
        Copy => (Inst::Copy { dst: ValueId(0), value: ValueId(1) }, t(&[Type::I64, Type::I64])),
        Build => (Inst::Build { dst: ValueId(0), name: "S".to_string(), fields: vec![ValueId(1)] }, t(&[Type::Struct("S".to_string()), Type::I64])),
        Field => (Inst::Field { dst: ValueId(0), value: ValueId(1), index: 0 }, t(&[Type::I64, Type::Struct("S".to_string())])),
        List => (Inst::List { dst: ValueId(0), ty: Type::List(Box::new(Type::I64)), values: vec![ValueId(1)] }, t(&[Type::List(Box::new(Type::I64)), Type::I64])),
        Length => (Inst::Length { dst: ValueId(0), value: ValueId(1) }, t(&[Type::I64, Type::List(Box::new(Type::I64))])),
        TextLength => (Inst::TextLength { dst: ValueId(0), value: ValueId(1) }, t(&[Type::I64, Type::String])),
        TextByte => (Inst::TextByte { dst: ValueId(0), text: ValueId(1), position: ValueId(2) }, t(&[Type::I64, Type::String, Type::I64])),
        ReadBytes => (Inst::ReadBytes { dst: ValueId(0), path: ValueId(1) }, t(&[Type::I64, Type::String])),
        Open => (Inst::Open { dst: ValueId(0), path: ValueId(1), create: false }, t(&[Type::File, Type::String])),
        ReadText => (Inst::ReadText { dst: ValueId(0), file: ValueId(1) }, t(&[Type::String, Type::File])),
        WriteText => (Inst::WriteText { file: ValueId(0), text: ValueId(1) }, t(&[Type::File, Type::String])),
        WriteBytes => (Inst::WriteBytes { file: ValueId(0), bytes: ValueId(1) }, t(&[Type::File, Type::List(Box::new(Type::I64))])),
        Release => (Inst::Release { file: ValueId(0), close: true }, t(&[Type::File])),
        IntText => (Inst::IntText { dst: ValueId(0), value: ValueId(1) }, t(&[Type::String, Type::I64])),
        FloatText => (Inst::FloatText { dst: ValueId(0), value: ValueId(1) }, t(&[Type::String, Type::F64])),
        FloatParse => (Inst::FloatParse { dst: ValueId(0), text: ValueId(1) }, t(&[Type::Optional(Box::new(Type::F64)), Type::String])),
        TextSlice => (Inst::TextSlice { dst: ValueId(0), text: ValueId(1), from: ValueId(2), to: ValueId(3) }, t(&[Type::String, Type::String, Type::I64, Type::I64])),
        At => (Inst::At { dst: ValueId(0), value: ValueId(1), index: ValueId(2) }, t(&[Type::I64, Type::List(Box::new(Type::I64)), Type::I64])),
        Subsequence => (Inst::Subsequence { dst: ValueId(0), ty: Type::List(Box::new(Type::I64)), list: ValueId(1), from: ValueId(2), to: ValueId(3) }, t(&[Type::List(Box::new(Type::I64)), Type::List(Box::new(Type::I64)), Type::I64, Type::I64])),
        Append => (Inst::Append { dst: ValueId(0), value: ValueId(1), element: ValueId(2), in_place: false }, t(&[Type::List(Box::new(Type::I64)), Type::List(Box::new(Type::I64)), Type::I64])),
        Set => (Inst::Set { dst: ValueId(0), ty: Type::Set(Box::new(Type::I64)), values: vec![ValueId(1)] }, t(&[Type::Set(Box::new(Type::I64)), Type::I64])),
        Func => (Inst::Func { dst: ValueId(0), ty: Type::Function(vec![Type::I64], Box::new(Type::Unit)), name: "f".to_string() }, t(&[Type::Function(vec![Type::I64], Box::new(Type::Unit))])),
        Closure => (Inst::Closure { dst: ValueId(0), ty: Type::Function(vec![Type::I64], Box::new(Type::Unit)), name: "f".to_string(), captures: vec![ValueId(1)] }, t(&[Type::Function(vec![Type::I64], Box::new(Type::Unit)), Type::I64])),
        CallValue => (Inst::CallValue { dst: ValueId(0), ty: Type::Function(vec![Type::I64], Box::new(Type::Unit)), callee: ValueId(1), args: vec![ValueId(2)], offset: 0, line: 1 }, t(&[Type::I64, Type::Function(vec![Type::I64], Box::new(Type::Unit)), Type::I64])),
        SetHas => (Inst::SetHas { dst: ValueId(0), set: ValueId(1), value: ValueId(2) }, t(&[Type::Bool, Type::Set(Box::new(Type::I64)), Type::I64])),
        SetValues => (Inst::SetValues { dst: ValueId(0), set: ValueId(1) }, t(&[Type::List(Box::new(Type::I64)), Type::Set(Box::new(Type::I64))])),
        Map => (Inst::Map { dst: ValueId(0), ty: Type::Map(Box::new(Type::String), Box::new(Type::I64)), keys: vec![ValueId(1)], values: vec![ValueId(2)] }, t(&[Type::Map(Box::new(Type::String), Box::new(Type::I64)), Type::String, Type::I64])),
        MapGet => (Inst::MapGet { dst: ValueId(0), ty: Type::I64, map: ValueId(1), key: ValueId(2) }, t(&[Type::I64, Type::Map(Box::new(Type::String), Box::new(Type::I64)), Type::String])),
        MapHas => (Inst::MapHas { dst: ValueId(0), map: ValueId(1), key: ValueId(2) }, t(&[Type::Bool, Type::Map(Box::new(Type::String), Box::new(Type::I64)), Type::String])),
        MapKeys => (Inst::MapKeys { dst: ValueId(0), map: ValueId(1) }, t(&[Type::List(Box::new(Type::String)), Type::Map(Box::new(Type::String), Box::new(Type::I64))])),
        MapValues => (Inst::MapValues { dst: ValueId(0), map: ValueId(1) }, t(&[Type::List(Box::new(Type::I64)), Type::Map(Box::new(Type::String), Box::new(Type::I64))])),
        Range => (Inst::Range { dst: ValueId(0), from: ValueId(1), to: ValueId(2) }, t(&[Type::Range, Type::I64, Type::I64])),
        RangeFrom => (Inst::RangeFrom { dst: ValueId(0), value: ValueId(1) }, t(&[Type::Range, Type::I64])),
        RangeTo => (Inst::RangeTo { dst: ValueId(0), value: ValueId(1) }, t(&[Type::Range, Type::I64])),
        Tuple => (Inst::Tuple { dst: ValueId(0), values: vec![ValueId(1)] }, t(&[Type::Tuple(vec![Type::I64]), Type::I64])),
        Element => (Inst::Element { dst: ValueId(0), value: ValueId(1), index: 0 }, t(&[Type::I64, Type::Tuple(vec![Type::I64])])),
        Some => (Inst::Some { dst: ValueId(0), value: ValueId(1) }, t(&[Type::Optional(Box::new(Type::I64)), Type::I64])),
        None => (Inst::None { dst: ValueId(0), ty: Type::Optional(Box::new(Type::I64)) }, t(&[Type::Optional(Box::new(Type::I64))])),
        IsSome => (Inst::IsSome { dst: ValueId(0), value: ValueId(1) }, t(&[Type::Bool, Type::Optional(Box::new(Type::I64))])),
        Unwrap => (Inst::Unwrap { dst: ValueId(0), value: ValueId(1) }, t(&[Type::I64, Type::Optional(Box::new(Type::I64))])),
        Convert => (Inst::Convert { dst: ValueId(0), value: ValueId(1), to: Type::F64 }, t(&[Type::F64, Type::I64])),
        Not => (Inst::Not { dst: ValueId(0), value: ValueId(1) }, t(&[Type::Bool, Type::Bool])),
        Case => (Inst::Case { dst: ValueId(0), enumeration: "E".to_string(), case: "A".to_string(), fields: vec![ValueId(1)] }, t(&[Type::Enum("E".to_string()), Type::I64])),
        IsCase => (Inst::IsCase { dst: ValueId(0), value: ValueId(1), case: "A".to_string() }, t(&[Type::Bool, Type::Enum("E".to_string())])),
        CaseField => (Inst::CaseField { dst: ValueId(0), value: ValueId(1), case: "A".to_string(), index: 0 }, t(&[Type::I64, Type::Enum("E".to_string())])),
        Phi => (Inst::Phi { dst: ValueId(0), ty: Type::I64, incoming: vec![(BlockId(0), ValueId(1))] }, t(&[Type::I64, Type::I64])),
        Jump => (Inst::Jump { target: BlockId(0) }, t(&[Type::I64])),
        Branch => (Inst::Branch { cond: ValueId(0), then_block: BlockId(0), else_block: BlockId(0) }, t(&[Type::Bool])),
        Trap => (Inst::Trap { reason: "trap".to_string() }, t(&[])),
        Panic => (Inst::Panic { message: ValueId(0), offset: 0, assertion: false }, t(&[Type::String])),
        Return => (Inst::Return { value: Some(ValueId(0)) }, t(&[Type::I64])),
    }

    /// A module declaring one struct and one enum, and a function `f` whose block holds one spawn of
    /// itself: `build`, `field` and the case instructions read a declaration, and `spawnable`
    /// answers the functions the module's instructions spawn.
    fn fixture() -> (Module, Function) {
        let callee = Function {
            captures: 0,
            name: "f".to_string(),
            params: Vec::new(),
            result: Type::Unit,
            blocks: vec![Block {
                id: BlockId(0),
                insts: vec![Inst::Spawn {
                    dst: ValueId(0),
                    function: "f".to_string(),
                    offset: 0,
                    line: 0,
                }],
                lines: vec![0],
                spans: vec![Default::default()],
                scopes: vec![0],
            }],
            scopes: vec![None],
            variables: Vec::new(),
        };
        let module = Module {
            structs: vec![StructDef {
                name: "S".to_string(),
                fields: vec![("x".to_string(), Type::I64)],
            }],
            enums: vec![EnumDef {
                name: "E".to_string(),
                cases: vec![
                    ("A".to_string(), vec![Type::I64]),
                    ("B".to_string(), vec![Type::I64]),
                ],
            }],
            functions: vec![
                callee,
                // A function whose one parameter takes two slots, for the multi-slot call shape.
                Function {
                    captures: 0,
                    name: "g".to_string(),
                    params: vec![Type::Struct("S".to_string())],
                    result: Type::Unit,
                    blocks: Vec::new(),
                    scopes: Vec::new(),
                    variables: Vec::new(),
                },
            ],
        };
        let function = Function {
            captures: 0,
            name: "main".to_string(),
            // One parameter, because `Inst::Param` reads the type of the parameter it names.
            params: vec![Type::I64],
            result: Type::Unit,
            blocks: Vec::new(),
            scopes: Vec::new(),
            variables: Vec::new(),
        };
        (module, function)
    }

    /// The kinds the emitter refuses by name, with the code it refuses them with: the emitter saying
    /// it does not write this shape yet, not a shape the encoder could not read. Asserted exactly,
    /// so a new refusal is red rather than counted as coverage.
    const REFUSED: [(&str, &str); 1] = [("map_get", "YEV5028")];

    /// The kinds that write no line by design: a `phi` is not an instruction in the output, because
    /// the value is moved into its slot by the `copy` the predecessor writes. Recorded so that a
    /// shape which starts writing nothing is red.
    const SILENT: [&str; 1] = ["phi"];

    #[test]
    fn every_shape_the_emitter_can_write_is_a_line_the_encoder_parses() {
        let (module, function) = fixture();
        let mut refusals = Vec::new();
        let mut silent = Vec::new();
        let mut lines = 0usize;
        let mut written = 0usize;
        let mut written_kinds: Vec<&'static str> = Vec::new();
        for (inst, types) in samples() {
            every_variant_is_listed(&inst);
            let name = crate::yir::kind(&inst);
            assert!(
                crate::yir::emission_coverage::ALL.contains(&name),
                "the sample for {name} is not a kind the record names"
            );
            let layout = Layout::of(&module, &types, std::collections::HashSet::new());
            let mut out = String::new();
            // A refusal is not coverage: it is collected and asserted empty below, so a type the
            // fixture got wrong cannot be counted as a shape the encoder parsed.
            if let Err(diagnostic) = emit_inst(
                &mut out, &module, &function, &types, &layout, &inst, "main_end",
            ) {
                refusals.push(format!(
                    "{name}: {}: {}",
                    diagnostic.code, diagnostic.message
                ));
                continue;
            }
            let mut emitted = 0usize;
            for line in out.lines() {
                let line = line.trim();
                if line.is_empty()
                    || line.starts_with('#')
                    || line.starts_with('.')
                    || line.ends_with(':')
                {
                    continue;
                }
                emitted += 1;
                lines += 1;
                let converted = crate::dialect::to_yma(line);
                let converted = converted.trim();
                if converted.is_empty() {
                    continue;
                }
                if let Err(diagnostic) = crate::yma::parse(converted) {
                    refusals.push(format!(
                        "{name}: {converted:?}: {}: {}",
                        diagnostic.code, diagnostic.message
                    ));
                }
            }
            if emitted == 0 {
                silent.push(name);
            } else {
                written += 1;
                written_kinds.push(name);
            }
        }
        refusals.sort();
        refusals.dedup();
        silent.sort();
        silent.dedup();
        println!("{written} samples wrote {lines} lines");
        // Every refusal is the emitter's own, of a shape it says it does not write yet, and the set
        // is exactly the one recorded: a shape that starts being refused, or a line the encoder
        // cannot read, is red here rather than counted as a shape covered.
        let refused: Vec<&str> = refusals
            .iter()
            .map(|refusal| refusal.split(':').next().unwrap_or(refusal))
            .collect();
        let expected: Vec<&str> = REFUSED.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(
            refused, expected,
            "the shapes the emitter refuses are not the recorded ones: {refusals:?}"
        );
        for (kind, code) in REFUSED {
            assert!(
                refusals
                    .iter()
                    .any(|refusal| refusal.starts_with(kind) && refusal.contains(code)),
                "the refusal of {kind} is not {code}: {refusals:?}"
            );
        }
        assert_eq!(
            silent, SILENT,
            "the shapes that write no line are not the recorded ones: {silent:?}"
        );
        // The kinds the record says are covered in the emitter, held to the samples that wrote:
        // `float_parse` is reached by the corpus walk only in the lowering, because the program that
        // reaches it is one the emitter refuses, so this is the only check that holds its line.
        for covered in ["float_parse", "not", "map", "map_has"] {
            assert!(
                written_kinds.contains(&covered),
                "the record says {covered} is covered and no sample wrote a line for it: {:?}",
                written_kinds
            );
        }
        assert!(lines > 200, "the samples wrote {lines} lines");
    }
}

#[cfg(test)]
mod arena_tests {
    use super::*;

    /// The default the promise is about: a build that asks for nothing gets 8 MiB.
    ///
    /// This is the assertion that makes a change to the default a visible decision in a diff rather
    /// than something that happens while someone is threading a parameter.
    #[test]
    fn the_default_arena_is_eight_mebibytes() {
        set_arena_bytes(None);
        assert_eq!(arena_bytes(), 8 * 1024 * 1024, "the default arena is 8 MiB");
    }

    /// The emitted `.space` is the constant, and it is read back out of the text rather than trusted.
    ///
    /// One ceiling written in two places is a ceiling that can drift: this parses the number out of the
    /// directive the back end writes and holds it to `ARENA`, so a second copy cannot come back.
    #[test]
    fn the_emitted_arena_is_the_constant() {
        let directive = arena_directive();
        let marker = "yev_arena:\n    .space ";
        let at = directive
            .find(marker)
            .expect("the directive declares the arena");
        let digits: String = directive[at + marker.len()..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let written: usize = digits.parse().expect("the directive writes a number");
        assert_eq!(
            written,
            arena_bytes(),
            "the emitted arena is {written} bytes and the size asked for is {}",
            arena_bytes()
        );
    }
}
