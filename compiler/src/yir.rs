//! YIR: the intermediate representation, and the validator that decides whether a module is one
//! (part 16 §16.2, YEV-CMP-02).
//!
//! YIR is typed, it is in SSA form, and it is independent of any back end: a module is a list of
//! functions, a function is a list of blocks, a block is a list of instructions that ends with
//! exactly one terminator, and every value is defined once and used only after its definition in
//! the function's block order. Nothing here knows about registers, instructions or a target.
//!
//! The validator is the stage's verifiable output (YEV-CMP-01): it answers whether a module is a
//! YIR module at all, and every rule it enforces has a code of its own, so a module a lowering
//! produced and a module a test built by hand are held to the same rules.

use std::collections::{HashMap, HashSet};

/// A type in YIR. The set is closed and small on purpose: a type arrives here only after the
/// checker has decided what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// A 64-bit signed integer.
    I64,
    /// A 64-bit float.
    F64,
    /// `true` or `false`.
    Bool,
    /// No value: what a function that returns nothing returns.
    Unit,
    /// `String`, a UTF-8 text.
    String,
    /// `File`: a handle on a file the module opened, owned by the scope that opened it.
    File,
    /// A struct the module declares, by name.
    Struct(String),
    /// An enum the module declares, by name.
    Enum(String),
    /// `?T`: either a `T` or nothing.
    Optional(Box<Type>),
    /// `(A, B)`: values in order, each with its own type.
    Tuple(Vec<Type>),
    /// `[T]`: a handle to storage the module owns, holding values of one type in order.
    List(Box<Type>),
    /// `Range`: the numbers between two bounds, produced one at a time.
    Range,
    /// `Map<K, V>`: a handle to storage the module owns, holding keys and values in the order the
    /// keys were first written.
    Map(Box<Type>, Box<Type>),
    /// `Set<T>`: a handle to storage the module owns, holding values of one type in the order they
    /// were first written, each value once.
    Set(Box<Type>),
    /// `(A, B) -> R`: a function value, which is a named function of that type.
    Function(Vec<Type>, Box<Type>),
    /// `Task<T>`: a handle to a task, which is the identity the runtime gave it, one word wide.
    Task(Box<Type>),
}

impl Type {
    /// The IR type a checked type lowers to, or nothing when the IR has no spelling for it.
    ///
    /// The form writes a type the way this file writes one - `[Int64]`, `Map<String, Int64>`,
    /// `?Int64` - and the checker names the same types its own way (`List<Int64>`), so a table that
    /// printed the checker's spelling would spell a type the form never writes. One spelling, and it
    /// is this one.
    pub fn from_checked(ty: &crate::types::Type) -> Option<Type> {
        use crate::types::{Type as Checked, Width};
        match ty {
            Checked::Bool => Some(Type::Bool),
            Checked::Int(Width::W64) => Some(Type::I64),
            Checked::Float(Width::W64) => Some(Type::F64),
            Checked::String => Some(Type::String),
            Checked::Unit => Some(Type::Unit),
            Checked::File => Some(Type::File),
            Checked::Option(inner) => Some(Type::Optional(Box::new(Type::from_checked(inner)?))),
            Checked::List(element) => Some(Type::List(Box::new(Type::from_checked(element)?))),
            Checked::Range => Some(Type::Range),
            Checked::Map(key, value) => Some(Type::Map(
                Box::new(Type::from_checked(key)?),
                Box::new(Type::from_checked(value)?),
            )),
            Checked::Set(element) => Some(Type::Set(Box::new(Type::from_checked(element)?))),
            Checked::Struct(name) => Some(Type::Struct(name.clone())),
            Checked::Enum(name) => Some(Type::Enum(name.clone())),
            Checked::Tuple(elements) => {
                let mut out = Vec::new();
                for element in elements {
                    out.push(Type::from_checked(element)?);
                }
                Some(Type::Tuple(out))
            }
            Checked::Function(inputs, output, _) => {
                let mut out = Vec::new();
                for input in inputs {
                    out.push(Type::from_checked(input)?);
                }
                Some(Type::Function(out, Box::new(Type::from_checked(output)?)))
            }
            Checked::Task(inner) => Some(Type::Task(Box::new(Type::from_checked(inner)?))),
            _ => None,
        }
    }

    /// The type as a diagnostic writes it.
    pub fn written(&self) -> String {
        match self {
            Type::I64 => "Int64".to_string(),
            Type::F64 => "Float64".to_string(),
            Type::Bool => "Bool".to_string(),
            Type::Unit => "Unit".to_string(),
            Type::String => "String".to_string(),
            Type::File => "File".to_string(),
            Type::Struct(name) => name.clone(),
            Type::Enum(name) => name.clone(),
            Type::Optional(inner) => format!("?{}", inner.written()),
            Type::Tuple(elements) => {
                let written: Vec<String> = elements.iter().map(Type::written).collect();
                format!("({})", written.join(", "))
            }
            Type::List(element) => format!("[{}]", element.written()),
            Type::Range => "Range".to_string(),
            Type::Map(key, value) => format!("Map<{}, {}>", key.written(), value.written()),
            Type::Set(element) => format!("Set<{}>", element.written()),
            Type::Function(inputs, output) => {
                let written: Vec<String> = inputs.iter().map(Type::written).collect();
                format!("({}) -> {}", written.join(", "), output.written())
            }
            Type::Task(inner) => format!("Task<{}>", inner.written()),
        }
    }
}

/// The number of a value. Values are numbered per function, in the order they are defined, so a
/// use that names a number not yet defined is a use before the definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(pub u32);

/// The number of a block, in the function's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

/// A constant a `const` instruction defines.
#[derive(Clone, Debug, PartialEq)]
pub enum Constant {
    /// A 64-bit integer.
    Int(i64),
    /// A 64-bit float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// The unit value.
    Unit,
    /// A UTF-8 text.
    Str(String),
}

impl Constant {
    /// The type of the constant.
    pub fn ty(&self) -> Type {
        match self {
            Constant::Int(_) => Type::I64,
            Constant::Float(_) => Type::F64,
            Constant::Bool(_) => Type::Bool,
            Constant::Unit => Type::Unit,
            Constant::Str(_) => Type::String,
        }
    }
}

/// A binary operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `==`
    Eq,
    /// `!=`
    NotEq,
    /// `<`
    Lt,
    /// `<=`
    Le,
}

impl Op {
    /// Whether the operation takes two operands of this type. Both operands have the one type: YIR
    /// carries no conversion of its own, so `1 + 1.0` is not an instruction here but two values
    /// and nothing that takes them.
    pub fn takes(&self, ty: &Type) -> bool {
        match self {
            Op::Add => matches!(ty, Type::I64 | Type::F64 | Type::String),
            Op::Sub | Op::Mul | Op::Div => matches!(ty, Type::I64 | Type::F64),
            Op::Rem => matches!(ty, Type::I64),
            Op::Eq | Op::NotEq => true,
            Op::Lt | Op::Le => matches!(ty, Type::I64 | Type::F64),
        }
    }

    /// The type the operation defines, for operands of a type it takes.
    pub fn result(&self, ty: &Type) -> Type {
        match self {
            Op::Eq | Op::NotEq | Op::Lt | Op::Le => Type::Bool,
            _ => ty.clone(),
        }
    }

    /// The operator as the source writes it.
    pub fn written(&self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "*",
            Op::Div => "/",
            Op::Rem => "%",
            Op::Eq => "==",
            Op::NotEq => "!=",
            Op::Lt => "<",
            Op::Le => "<=",
        }
    }
}

/// One instruction. The first four define a value, `copy` names one again, `print` writes values and
/// defines nothing, `phi`
/// chooses a value by the block the block was entered from, and the last four end a block.
#[derive(Clone, Debug)]
pub enum Inst {
    /// A constant.
    Const { dst: ValueId, value: Constant },
    /// A binary operation on two values.
    Bin {
        dst: ValueId,
        op: Op,
        lhs: ValueId,
        rhs: ValueId,
        /// Whether a `+` on two texts may append to the left one where it is, because the value is
        /// uniquely owned (`compiler/src/unique.rs`) and its run ends where the arena's next
        /// allocation begins. False unless the lowering set it: a struct variant has no partial
        /// default, so every construction has to say which side it is on, and an instruction built
        /// without the analysis copies - which is always correct and only slower.
        in_place: bool,
    },
    /// The parameter at `index`.
    Param { dst: ValueId, index: usize },
    /// A call to another function of the module.
    Call {
        dst: ValueId,
        function: String,
        args: Vec<ValueId>,
        /// Where the call is written, as a byte offset into the program's text: a report that names
        /// the calls in progress names this position, so the module says what the interpreter says
        /// (part 12 §12.8).
        offset: u32,
        /// The line that offset falls on, recorded when the module is built. A module carries the
        /// number and not the text, so a report can name the line a call is written on without the
        /// source being present at run time (part 12 §12.8, part 16 §16.5).
        line: usize,
    },
    /// Start a task from a function of the module, and answer the identity the runtime gave it.
    ///
    /// The child runs to completion inside this instruction and the run continues after it, so
    /// there is nothing to switch to and no stack of its own: `docs/ydi.md` says what that makes
    /// of the tree a debugger draws. `join` is not an instruction at all, because a task that has
    /// already finished has nothing to wait for; the slot a `join` is written at is a slot like
    /// any other, and the record says so.
    Spawn {
        dst: ValueId,
        function: String,
        /// Where the spawn is written, as a byte offset into the program's text: a report that
        /// names the calls in progress names the spawn as a call (part 12 §12.8).
        offset: u32,
        /// The line that offset falls on, so a report names the line the spawn is written on.
        line: usize,
    },
    /// Wait for a task: run the queue until the task this value names has finished.
    ///
    /// A task does not run where it is spawned. It is queued there and runs when a `join` drains the
    /// queue, or when the run ends, in the order the tasks were spawned (part 13 §13.4). This
    /// instruction defines nothing: the join's own answer is a `Unit` the lowering writes beside it.
    Join { value: ValueId },
    /// Write the values to the program's output, separated by a space, and end the line.
    Print { values: Vec<ValueId> },
    /// A value under another name, so a `phi` can name a value defined in the block it comes from.
    Copy { dst: ValueId, value: ValueId },
    /// Build a struct the module declares from its fields, in order.
    Build {
        dst: ValueId,
        name: String,
        fields: Vec<ValueId>,
    },
    /// Read one field of a struct, by its position in the declaration.
    Field {
        dst: ValueId,
        value: ValueId,
        index: usize,
    },
    /// A list built from its values, in order, which is storage this instruction owns.
    ///
    /// The type is the whole list type, the way `none` carries its own, so a list of no values says
    /// what its values would have been and a value that is not the element type is refused.
    List {
        dst: ValueId,
        ty: Type,
        values: Vec<ValueId>,
    },
    /// The number of values a list holds.
    Length { dst: ValueId, value: ValueId },
    /// The number of bytes a text holds, as a number: `text_length` (part 09 §9.4).
    TextLength { dst: ValueId, value: ValueId },
    /// One byte of a text, as a number from 0 to 255: `text_byte` (part 09 §9.4). A position the
    /// text does not have stops the run, in the words the interpreter uses for the same condition.
    TextByte {
        dst: ValueId,
        text: ValueId,
        position: ValueId,
    },
    /// The bytes of the file a text names, as a list of numbers, or none when it cannot be read
    /// (part 20 §20.5).
    ReadBytes { dst: ValueId, path: ValueId },
    /// Open a file for reading, or create it for writing: `dst` is the handle.
    Open {
        dst: ValueId,
        path: ValueId,
        /// True for `create`, which makes the file and empties it.
        create: bool,
    },
    /// What is left in the file, from the handle's position, as a text.
    ReadText { dst: ValueId, file: ValueId },
    /// Write a text's bytes through a handle.
    WriteText { file: ValueId, text: ValueId },
    /// `write_bytes`: the bytes of a list, written at the handle's position.
    WriteBytes { file: ValueId, bytes: ValueId },
    /// The name that held a handle stops holding it: `close` when it was the scope's last hold,
    /// which closes the file, and not when the handle moved into a scope that now owns it.
    Release { file: ValueId, close: bool },
    /// The decimal digits of an integer, as a text: `int_text` (part 20 §20.2). The magnitude is
    /// taken as an unsigned value, so every `Int64` converts, the one whose magnitude does not fit
    /// a positive `Int64` included.
    IntText { dst: ValueId, value: ValueId },
    /// The decimal form of a float, as a text: `float_text` (part 20 §20.2).
    FloatText { dst: ValueId, value: ValueId },
    /// The nearest float to the decimal a text holds, or `none`: `float_parse` (part 20 §20.2).
    FloatParse { dst: ValueId, text: ValueId },
    /// The bytes between two positions of a text: `text_slice` (part 09 §9.4). A range the text does
    /// not have stops the run, and so does a cut that falls inside a character.
    TextSlice {
        dst: ValueId,
        text: ValueId,
        from: ValueId,
        to: ValueId,
    },
    /// One value of a list, by a position the run checks against its length.
    At {
        dst: ValueId,
        value: ValueId,
        index: ValueId,
    },
    /// A copy of a range of a list: the values from `from` up to `to`, in a list of their own, so
    /// the list the operand names is untouched. The run checks that the range is inside the list.
    Subsequence {
        dst: ValueId,
        ty: Type,
        list: ValueId,
        from: ValueId,
        to: ValueId,
    },
    /// A list with one more value at its end: new storage, so the list the operand names does not
    /// change - unless `in_place` says the list is this instruction's alone, in which case the back
    /// end may grow it where it is (`compiler/src/unique.rs`).
    Append {
        dst: ValueId,
        value: ValueId,
        element: ValueId,
        /// Whether the list the push was handed is owned by this push alone, so growing it where it
        /// is cannot change a value a program can still read. A back end that cannot grow in place
        /// ignores this and copies, which is always correct.
        in_place: bool,
    },
    /// A set built from its values, in order: storage this instruction owns, where a value written
    /// twice is kept once, in the position it was first written.
    Set {
        dst: ValueId,
        ty: Type,
        values: Vec<ValueId>,
    },
    /// A named function of the module as a value of its function type.
    Func {
        dst: ValueId,
        ty: Type,
        name: String,
    },
    /// A function together with the copies it captured: the shape every function value has, so that
    /// `call_value` calls one kind of thing rather than two. `func` builds one with no captures, and
    /// the lift a lambda needs builds one with the values it captured; `ty` is the signature the
    /// value has, which never carries the captures, because they belong to a value and not to a type.
    Closure {
        dst: ValueId,
        ty: Type,
        name: String,
        captures: Vec<ValueId>,
    },
    /// A call through a value: the callee is a function value, and the arguments are its own.
    CallValue {
        dst: ValueId,
        ty: Type,
        callee: ValueId,
        args: Vec<ValueId>,
        /// Where the call is written, as a byte offset into the program's text: a report names the
        /// calls in progress, and a call through a value is one of them (part 12 §12.8).
        ///
        /// A call names the line it is written on as well as its offset, because a frame of a report
        /// prints the line. This one carries both, the way a direct call does: the back end emits a
        /// frame for it from the callee's written name, which the value itself holds, and the line
        /// written here (part 12 §12.8).
        offset: u32,
        line: u32,
    },
    /// Whether a set holds a value.
    SetHas {
        dst: ValueId,
        set: ValueId,
        value: ValueId,
    },
    /// A set's values, in the order they were first written.
    SetValues { dst: ValueId, set: ValueId },
    /// A map built from its keys and values, in order: storage this instruction owns, where a key
    /// written twice keeps its first position and its last value.
    Map {
        dst: ValueId,
        ty: Type,
        keys: Vec<ValueId>,
        values: Vec<ValueId>,
    },
    /// The value a key holds, as an optional that is not there when the map has no such key.
    MapGet {
        dst: ValueId,
        ty: Type,
        map: ValueId,
        key: ValueId,
    },
    /// Whether a map holds a key.
    MapHas {
        dst: ValueId,
        map: ValueId,
        key: ValueId,
    },
    /// A map's keys, in the order they were first written.
    MapKeys { dst: ValueId, map: ValueId },
    /// A map's values, in the order their keys were first written.
    MapValues { dst: ValueId, map: ValueId },
    /// The numbers from `from` up to `to`, exclusive at the top: a value a loop walks.
    Range {
        dst: ValueId,
        from: ValueId,
        to: ValueId,
    },
    /// The number a range starts at.
    RangeFrom { dst: ValueId, value: ValueId },
    /// The number a range stops below.
    RangeTo { dst: ValueId, value: ValueId },
    /// A tuple built from its values, in order.
    Tuple { dst: ValueId, values: Vec<ValueId> },
    /// One element of a tuple, by its position.
    Element {
        dst: ValueId,
        value: ValueId,
        index: usize,
    },
    /// A value of an optional type that is there.
    Some { dst: ValueId, value: ValueId },
    /// A value of an optional type that is not there.
    None { dst: ValueId, ty: Type },
    /// Whether an optional value is there.
    IsSome { dst: ValueId, value: ValueId },
    /// The value an optional holds, which is read only where `is_some` said it is there.
    Unwrap { dst: ValueId, value: ValueId },
    /// The value converted to another type, when both are types this instruction carries.
    Convert {
        dst: ValueId,
        value: ValueId,
        to: Type,
    },
    /// The opposite of a `Bool`.
    Not { dst: ValueId, value: ValueId },
    /// Build a case of an enum the module declares, from the case's fields in order.
    Case {
        dst: ValueId,
        enumeration: String,
        case: String,
        fields: Vec<ValueId>,
    },
    /// Whether a value is this case of its enum.
    IsCase {
        dst: ValueId,
        value: ValueId,
        case: String,
    },
    /// One field of a case, by its position in that case's declaration.
    CaseField {
        dst: ValueId,
        value: ValueId,
        case: String,
        index: usize,
    },
    /// The value the block was entered with: one incoming value per block that can enter it.
    Phi {
        dst: ValueId,
        ty: Type,
        incoming: Vec<(BlockId, ValueId)>,
    },
    /// Go to a block.
    Jump { target: BlockId },
    /// Go to one of two blocks, by a condition.
    Branch {
        cond: ValueId,
        then_block: BlockId,
        else_block: BlockId,
    },
    /// Stop the run: a path the source says the program does not take, which a lowering reaches
    /// and cannot continue from. `reason` says what the source was doing there, so a run that
    /// arrives reports the construct rather than a number.
    Trap { reason: String },
    /// Stop the run the way `panic` does: the message the program built, and where it is written, so
    /// the report names the position and every call in progress (part 12 §12.8).
    Panic {
        message: ValueId,
        offset: u32,
        /// Whether the report is an assertion's rather than a `panic`'s: the two are different
        /// sentences with different numbers, and a module that carried only the text would have to
        /// read its own message to know which it is (part 12 §12.8).
        assertion: bool,
    },
    /// Leave the function with a value, or with nothing.
    Return { value: Option<ValueId> },
}

impl Inst {
    /// The value the instruction defines, when it defines one.
    pub fn defined(&self) -> Option<ValueId> {
        match self {
            Inst::Const { dst, .. }
            | Inst::Bin { dst, .. }
            | Inst::Param { dst, .. }
            | Inst::Call { dst, .. }
            | Inst::Spawn { dst, .. }
            | Inst::Copy { dst, .. }
            | Inst::Build { dst, .. }
            | Inst::Field { dst, .. }
            | Inst::Case { dst, .. }
            | Inst::IsCase { dst, .. }
            | Inst::CaseField { dst, .. }
            | Inst::Not { dst, .. }
            | Inst::Convert { dst, .. }
            | Inst::Some { dst, .. }
            | Inst::None { dst, .. }
            | Inst::IsSome { dst, .. }
            | Inst::Unwrap { dst, .. }
            | Inst::Func { dst, .. }
            | Inst::Closure { dst, .. }
            | Inst::CallValue { dst, .. }
            | Inst::Set { dst, .. }
            | Inst::SetHas { dst, .. }
            | Inst::SetValues { dst, .. }
            | Inst::Map { dst, .. }
            | Inst::MapGet { dst, .. }
            | Inst::MapHas { dst, .. }
            | Inst::MapKeys { dst, .. }
            | Inst::MapValues { dst, .. }
            | Inst::Range { dst, .. }
            | Inst::RangeFrom { dst, .. }
            | Inst::RangeTo { dst, .. }
            | Inst::Tuple { dst, .. }
            | Inst::Element { dst, .. }
            | Inst::List { dst, .. }
            | Inst::Length { dst, .. }
            | Inst::TextLength { dst, .. }
            | Inst::TextByte { dst, .. }
            | Inst::TextSlice { dst, .. }
            | Inst::ReadBytes { dst, .. }
            | Inst::Open { dst, .. }
            | Inst::ReadText { dst, .. }
            | Inst::IntText { dst, .. }
            | Inst::FloatText { dst, .. }
            | Inst::FloatParse { dst, .. }
            | Inst::Subsequence { dst, .. }
            | Inst::At { dst, .. }
            | Inst::Append { dst, .. } => Some(*dst),
            Inst::Print { .. }
            | Inst::Join { .. }
            | Inst::WriteText { .. }
            | Inst::WriteBytes { .. }
            | Inst::Release { .. }
            | Inst::Jump { .. }
            | Inst::Branch { .. }
            | Inst::Trap { .. }
            | Inst::Panic { .. }
            | Inst::Return { .. } => None,
            Inst::Phi { dst, .. } => Some(*dst),
        }
    }

    /// Rewrite every value this instruction names, both the one it defines and the ones it reads,
    /// through a map from the numbers a pass found to the numbers it left.
    ///
    /// A value is defined once and in order (part 16 §16.2), so a pass that removes an instruction
    /// closes the gap it left behind rather than leaving a number nothing defines.
    pub fn remap(&mut self, map: &std::collections::HashMap<u32, u32>) {
        fn renumber(id: &mut ValueId, map: &std::collections::HashMap<u32, u32>) {
            if let Some(moved) = map.get(&id.0) {
                id.0 = *moved;
            }
        }
        fn renumber_all(values: &mut [ValueId], map: &std::collections::HashMap<u32, u32>) {
            for value in values {
                renumber(value, map);
            }
        }
        match self {
            Inst::Const { dst, .. }
            | Inst::Param { dst, .. }
            | Inst::Func { dst, .. }
            | Inst::None { dst, .. } => renumber(dst, map),
            Inst::Bin { dst, lhs, rhs, .. } => {
                renumber(dst, map);
                renumber(lhs, map);
                renumber(rhs, map);
            }
            Inst::Call { dst, args, .. } => {
                renumber(dst, map);
                renumber_all(args, map);
            }
            Inst::Join { value } => renumber(value, map),
            // A spawn names a function of the module and reads no value of this one, so only the
            // identity it defines is renumbered.
            Inst::Spawn { dst, .. } => renumber(dst, map),
            Inst::Print { values } => renumber_all(values, map),
            Inst::Copy { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::Build { dst, fields, .. } => {
                renumber(dst, map);
                renumber_all(fields, map);
            }
            Inst::Field { dst, value, .. } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::List { dst, values, .. } => {
                renumber(dst, map);
                renumber_all(values, map);
            }
            Inst::Length { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::TextLength { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::TextByte {
                dst,
                text,
                position,
            } => {
                renumber(dst, map);
                renumber(text, map);
                renumber(position, map);
            }
            Inst::ReadBytes { dst, path } => {
                renumber(dst, map);
                renumber(path, map);
            }
            Inst::Open { dst, path, .. } => {
                renumber(dst, map);
                renumber(path, map);
            }
            Inst::ReadText { dst, file } => {
                renumber(dst, map);
                renumber(file, map);
            }
            Inst::WriteText { file, text } => {
                renumber(file, map);
                renumber(text, map);
            }
            Inst::WriteBytes { file, bytes } => {
                renumber(file, map);
                renumber(bytes, map);
            }
            Inst::Release { file, .. } => renumber(file, map),
            Inst::IntText { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::FloatText { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::FloatParse { dst, text } => {
                renumber(dst, map);
                renumber(text, map);
            }
            Inst::TextSlice {
                dst,
                text,
                from,
                to,
            } => {
                renumber(dst, map);
                renumber(text, map);
                renumber(from, map);
                renumber(to, map);
            }
            Inst::At { dst, value, index } => {
                renumber(dst, map);
                renumber(value, map);
                renumber(index, map);
            }
            Inst::Subsequence {
                dst,
                list,
                from,
                to,
                ..
            } => {
                renumber(dst, map);
                renumber(list, map);
                renumber(from, map);
                renumber(to, map);
            }
            Inst::Append {
                dst,
                value,
                element,
                ..
            } => {
                renumber(dst, map);
                renumber(value, map);
                renumber(element, map);
            }
            Inst::Set { dst, values, .. } => {
                renumber(dst, map);
                renumber_all(values, map);
            }
            Inst::Closure { dst, captures, .. } => {
                renumber(dst, map);
                renumber_all(captures, map);
            }
            Inst::CallValue {
                dst, callee, args, ..
            } => {
                renumber(dst, map);
                renumber(callee, map);
                renumber_all(args, map);
            }
            Inst::SetHas { dst, set, value } => {
                renumber(dst, map);
                renumber(set, map);
                renumber(value, map);
            }
            Inst::SetValues { dst, set } => {
                renumber(dst, map);
                renumber(set, map);
            }
            Inst::Map {
                dst, keys, values, ..
            } => {
                renumber(dst, map);
                renumber_all(keys, map);
                renumber_all(values, map);
            }
            Inst::MapGet {
                dst,
                map: from,
                key,
                ..
            }
            | Inst::MapHas {
                dst,
                map: from,
                key,
            } => {
                renumber(dst, map);
                renumber(from, map);
                renumber(key, map);
            }
            Inst::MapKeys { dst, map: from } | Inst::MapValues { dst, map: from } => {
                renumber(dst, map);
                renumber(from, map);
            }
            Inst::Range { dst, from, to } => {
                renumber(dst, map);
                renumber(from, map);
                renumber(to, map);
            }
            Inst::RangeFrom { dst, value } | Inst::RangeTo { dst, value } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::Tuple { dst, values } => {
                renumber(dst, map);
                renumber_all(values, map);
            }
            Inst::Element { dst, value, .. } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::Some { dst, value }
            | Inst::IsSome { dst, value }
            | Inst::Unwrap { dst, value }
            | Inst::Not { dst, value }
            | Inst::IsCase { dst, value, .. }
            | Inst::CaseField { dst, value, .. } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::Convert { dst, value, .. } => {
                renumber(dst, map);
                renumber(value, map);
            }
            Inst::Case { dst, fields, .. } => {
                renumber(dst, map);
                renumber_all(fields, map);
            }
            Inst::Phi { dst, incoming, .. } => {
                renumber(dst, map);
                for (_, value) in incoming {
                    renumber(value, map);
                }
            }
            Inst::Branch { cond, .. } => renumber(cond, map),
            Inst::Panic { message, .. } => renumber(message, map),
            Inst::Return { value } => {
                if let Some(value) = value {
                    renumber(value, map);
                }
            }
            Inst::Jump { .. } | Inst::Trap { .. } => {}
        }
    }

    /// The function of the module this instruction names, if it names one.
    ///
    /// This is the one place that answers the question, so a pass that has to keep a function alive
    /// because an instruction names it asks here rather than repeating the list: `optimise::uncalled`
    /// dropped a spawned function's body for exactly one release, because it listed the instructions
    /// that name a function and the list was one kind short (`docs/instructions.md`). A new
    /// instruction that names a function adds its arm here, and every pass that asks gets it.
    pub fn names_a_function(&self) -> Option<&str> {
        match self {
            Inst::Call { function, .. }
            | Inst::Spawn { function, .. }
            | Inst::Func { name: function, .. }
            | Inst::Closure { name: function, .. } => Some(function.as_str()),
            _ => None,
        }
    }

    /// Whether the instruction ends a block.
    pub fn is_terminator(&self) -> bool {
        matches!(
            self,
            Inst::Jump { .. }
                | Inst::Branch { .. }
                | Inst::Trap { .. }
                | Inst::Panic { .. }
                | Inst::Return { .. }
        )
    }

    /// The values the instruction reads, in order.
    pub fn uses(&self) -> Vec<ValueId> {
        match self {
            Inst::Const { .. } | Inst::Param { .. } => Vec::new(),
            // A spawn starts a function of the module and reads no value of this one: the function
            // is named, not carried.
            Inst::Spawn { .. } => Vec::new(),
            Inst::Bin { lhs, rhs, .. } => vec![*lhs, *rhs],
            Inst::Call { args, .. } => args.clone(),
            Inst::Join { value } => vec![*value],
            Inst::Panic { message, .. } => vec![*message],
            Inst::Print { values } => values.clone(),
            Inst::Copy { value, .. } => vec![*value],
            Inst::Build { fields, .. } => fields.clone(),
            Inst::Field { value, .. } => vec![*value],
            Inst::Case { fields, .. } => fields.clone(),
            Inst::IsCase { value, .. } => vec![*value],
            Inst::CaseField { value, .. } => vec![*value],
            Inst::Not { value, .. } => vec![*value],
            Inst::Convert { value, .. } => vec![*value],
            Inst::Some { value, .. } => vec![*value],
            Inst::Func { .. } => Vec::new(),
            Inst::Closure { captures, .. } => captures.clone(),
            Inst::CallValue { callee, args, .. } => {
                let mut uses = vec![*callee];
                uses.extend(args.iter().copied());
                uses
            }
            Inst::Set { values, .. } => values.clone(),
            Inst::SetHas { set, value, .. } => vec![*set, *value],
            Inst::SetValues { set, .. } => vec![*set],
            Inst::Map { keys, values, .. } => {
                let mut uses = keys.clone();
                uses.extend(values.iter().copied());
                uses
            }
            Inst::MapGet { map, key, .. } => vec![*map, *key],
            Inst::MapHas { map, key, .. } => vec![*map, *key],
            Inst::MapKeys { map, .. } | Inst::MapValues { map, .. } => vec![*map],
            Inst::Range { from, to, .. } => vec![*from, *to],
            Inst::RangeFrom { value, .. } | Inst::RangeTo { value, .. } => vec![*value],
            Inst::Tuple { values, .. } => values.clone(),
            Inst::List { values, .. } => values.clone(),
            Inst::Length { value, .. } => vec![*value],
            Inst::TextLength { value, .. } => vec![*value],
            Inst::TextByte { text, position, .. } => vec![*text, *position],
            Inst::TextSlice { text, from, to, .. } => vec![*text, *from, *to],
            Inst::ReadBytes { path, .. } => vec![*path],
            Inst::Open { path, .. } => vec![*path],
            Inst::ReadText { file, .. } => vec![*file],
            Inst::WriteText { file, text } => vec![*file, *text],
            Inst::WriteBytes { file, bytes } => vec![*file, *bytes],
            Inst::Release { file, .. } => vec![*file],
            Inst::IntText { value, .. } => vec![*value],
            Inst::FloatText { value, .. } => vec![*value],
            Inst::FloatParse { text, .. } => vec![*text],
            Inst::Subsequence { list, from, to, .. } => vec![*list, *from, *to],
            Inst::At { value, index, .. } => vec![*value, *index],
            Inst::Append { value, element, .. } => vec![*value, *element],
            Inst::Element { value, .. } => vec![*value],
            Inst::None { .. } => Vec::new(),
            Inst::IsSome { value, .. } | Inst::Unwrap { value, .. } => vec![*value],
            Inst::Phi { incoming, .. } => incoming.iter().map(|(_, value)| *value).collect(),
            Inst::Jump { .. } => Vec::new(),
            Inst::Branch { cond, .. } => vec![*cond],
            Inst::Trap { .. } => Vec::new(),
            Inst::Return { value } => value.iter().copied().collect(),
        }
    }
}

/// A block: instructions in order, the last of which ends it.
#[derive(Clone, Debug)]
pub struct Block {
    /// The block's number.
    pub id: BlockId,
    /// Its instructions.
    pub insts: Vec<Inst>,
    /// The source line each instruction was written on, one per instruction: what a debug build
    /// hands a debugger so an address can be read back as a line (part 31 §31.2).
    pub lines: Vec<u32>,
    /// The source range each instruction was written from, one per instruction, in bytes: where the
    /// lowering emitted it. A line cannot say where on the line, so a form that prints the lowering
    /// cannot catch the right instruction at the wrong place on the right line without this
    /// (`docs/bootstrap/lower.md`). Empty, like `lines`, for a module built by hand.
    pub spans: Vec<crate::span::Span>,
    /// The scope each instruction was written in, one per instruction, as an index into the
    /// function's `scopes`: the lowering knows it as it emits and nothing else can recover it
    /// (`docs/ydi.md`). Empty, like `lines`, for a module built by hand.
    pub scopes: Vec<u32>,
}

/// A name a function binds: the scope it was bound in, the name, its type, and the value it was
/// bound to (`docs/ydi.md`).
#[derive(Clone, Debug)]
pub struct Variable {
    /// The scope, as an index into the function's `scopes`.
    pub scope: u32,
    /// The name as the source wrote it.
    pub name: String,
    /// Its type.
    pub ty: Type,
    /// The value it was bound to.
    pub value: ValueId,
    /// The source line the name was bound on. A binding has no instruction of its own, so there is no
    /// slot to name: `let after = at;` emits nothing, and a reader that knows only the value's own slot
    /// reads the copy as though it had been bound where that value was made (`docs/ydi.md`).
    pub bound: Option<u32>,
}

/// A function.
#[derive(Clone, Debug)]
pub struct Function {
    /// Its name, which is what a call writes.
    pub name: String,
    /// The types of its parameters, in order.
    pub params: Vec<Type>,
    /// How many of its parameters are the captures of the anonymous function it is the body of.
    /// A lifted body's parameters are its captures first and then the closure's own arguments, and
    /// nothing in their types says where the boundary is: the emitter needs a static number to know
    /// which register an argument is in, and a count read out of the closure's block at run time is
    /// too late for that. Zero for every function a program writes.
    pub captures: usize,
    /// The type it returns.
    pub result: Type,
    /// Its blocks, the first of which is where it starts.
    pub blocks: Vec<Block>,
    /// Its scopes, in creation order: each is the scope it is written inside, `None` for the
    /// function's own. A scope is a region of the source, and the instructions inside it carry its
    /// index.
    pub scopes: Vec<Option<u32>>,
    /// The names it binds, in the order they were bound.
    pub variables: Vec<Variable>,
}

/// A module: the functions of one program.
#[derive(Clone, Debug)]
pub struct Module {
    /// The structs it declares.
    pub structs: Vec<StructDef>,
    /// The enums it declares.
    pub enums: Vec<EnumDef>,
    /// Its functions.
    pub functions: Vec<Function>,
}

/// An enum the module declares: its name and its cases, each with the types of its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumDef {
    /// Its name.
    pub name: String,
    /// Its cases, in the order they are declared.
    pub cases: Vec<(String, Vec<Type>)>,
}

/// A struct the module declares: its name and its fields, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructDef {
    /// Its name.
    pub name: String,
    /// Its fields, in the order they are declared.
    pub fields: Vec<(String, Type)>,
}

/// Why a module is not a YIR module: the rule it breaks, and where.
///
/// One table holds every rule, with the sentence the rule is stated by, so a code and its words
/// are written once and the published table in `docs/diagnostics.md` repeats them
/// (part 16 §16.2).
pub const RULES: &[(&str, &str)] = &[
    (
        "YEV5001",
        "a block ends with exactly one terminator, and nothing follows it",
    ),
    (
        "YEV5002",
        "a value is defined before it is used, and a function's parameters are all defined",
    ),
    (
        "YEV5003",
        "a value is defined once in order, and a jump goes to a block the function has",
    ),
    (
        "YEV5004",
        "a value an instruction takes has the type the instruction takes, and a branch tests a Bool",
    ),
    (
        "YEV5005",
        "a call or a spawn names a function the module declares and passes the number of arguments it takes",
    ),
    (
        "YEV5006",
        "a call passes an argument of the type the parameter has",
    ),
    ("YEV5007", "a return has the type the function returns"),
    ("YEV5008", "two functions do not share a name"),
    (
        "YEV5009",
        "a phi names one incoming value per block that enters it, defined in that block, and the phis come first",
    ),
    (
        "YEV5010",
        "a struct is built from the fields it declares and a field is read from a struct that has it",
    ),
    (
        "YEV5017",
        "an enum is built from a case it declares, and a case is tested and read from an enum that has it",
    ),
    (
        "YEV5030",
        "every instruction carries the source line it was written on, and a block has one line per instruction",
    ),
];

/// The terminator rule.
pub const TERMINATOR: usize = 0;
/// The line-per-instruction rule.
pub const LINES: usize = 11;
/// The definition-before-use rule.
pub const DEFINED: usize = 1;
/// The one-definition-and-a-real-block rule.
pub const ONE_DEFINITION: usize = 2;
/// The operand-type rule.
pub const OPERAND_TYPE: usize = 3;
/// The call-target rule.
pub const CALL: usize = 4;
/// The argument-type rule.
pub const ARGUMENT_TYPE: usize = 5;
/// The return-type rule.
pub const RETURN: usize = 6;
/// The one-name rule.
pub const NAME: usize = 7;
/// The phi rule.
pub const PHI: usize = 8;
/// The struct rule.
pub const STRUCT: usize = 9;
/// The enum rule.
pub const ENUM: usize = 10;

/// Why a module is not a YIR module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Which rule of [`RULES`] the module breaks.
    pub rule: usize,
    /// The function and block it breaks it in, and what is wrong there.
    pub message: String,
}

impl Violation {
    /// The code of the rule that was broken.
    pub fn code(&self) -> &'static str {
        RULES[self.rule].0
    }

    /// The sentence the rule is stated by.
    pub fn rule_text(&self) -> &'static str {
        RULES[self.rule].1
    }

    fn at(rule: usize, function: &Function, block: Option<&Block>, detail: String) -> Self {
        let where_ = match block {
            Some(block) => format!("function `{}`, block {}", function.name, block.id.0),
            None => format!("function `{}`", function.name),
        };
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(" ({detail})")
        };
        Violation {
            rule,
            message: format!("{where_}{detail}: {}", RULES[rule].1),
        }
    }
}

/// Decide whether a module is a YIR module, and say which rule it breaks when it is not.
pub fn validate(module: &Module) -> Result<(), Violation> {
    let mut names: HashSet<&str> = HashSet::new();
    for function in &module.functions {
        if !names.insert(function.name.as_str()) {
            return Err(Violation {
                rule: NAME,
                message: format!(
                    "function `{}` (the name is written twice): {}",
                    function.name, RULES[NAME].1
                ),
            });
        }
    }
    for enumeration in &module.enums {
        let mut cases: HashSet<&str> = HashSet::new();
        for (case, _) in &enumeration.cases {
            if !cases.insert(case.as_str()) {
                return Err(Violation {
                    rule: ENUM,
                    message: format!(
                        "enum `{}` declares case `{case}` twice: {}",
                        enumeration.name, RULES[ENUM].1
                    ),
                });
            }
        }
    }
    for function in &module.functions {
        validate_function(function, module)?;
    }
    Ok(())
}

fn validate_function(function: &Function, module: &Module) -> Result<(), Violation> {
    if function.blocks.is_empty() {
        return Err(Violation::at(
            TERMINATOR,
            function,
            None,
            "no blocks".to_string(),
        ));
    }
    // The type of every value the function defines, in definition order, and the block it is
    // defined in, which is what a phi's incoming value has to be.
    let mut types: Vec<Type> = Vec::new();
    let mut defined_in: Vec<BlockId> = Vec::new();
    let mut phis: Vec<Phi> = Vec::new();
    let mut parameters = 0usize;
    for block in &function.blocks {
        if block.insts.is_empty() {
            return Err(Violation::at(
                TERMINATOR,
                function,
                Some(block),
                "no instructions".to_string(),
            ));
        }
        // A module built by hand carries no source positions, and an empty list says so; a module
        // the lowering wrote carries one per instruction.
        if !block.scopes.is_empty() && block.scopes.len() != block.insts.len() {
            return Err(Violation::at(
                LINES,
                function,
                Some(block),
                format!(
                    "{} instructions and {} scopes",
                    block.insts.len(),
                    block.scopes.len()
                ),
            ));
        }
        if !block.lines.is_empty() && block.lines.len() != block.insts.len() {
            return Err(Violation::at(
                LINES,
                function,
                Some(block),
                format!(
                    "{} instructions and {} lines",
                    block.insts.len(),
                    block.lines.len()
                ),
            ));
        }
        let mut ended = false;
        let mut seen_non_phi = false;
        for (position, inst) in block.insts.iter().enumerate() {
            if ended {
                return Err(Violation::at(
                    TERMINATOR,
                    function,
                    Some(block),
                    "an instruction follows the terminator".to_string(),
                ));
            }
            let last = position + 1 == block.insts.len();
            if inst.is_terminator() && !last {
                return Err(Violation::at(
                    TERMINATOR,
                    function,
                    Some(block),
                    "the terminator is not last".to_string(),
                ));
            }
            if last && !inst.is_terminator() {
                return Err(Violation::at(
                    TERMINATOR,
                    function,
                    Some(block),
                    "the block does not end".to_string(),
                ));
            }
            ended = inst.is_terminator();
            if matches!(inst, Inst::Phi { .. }) {
                if seen_non_phi {
                    return Err(Violation::at(
                        PHI,
                        function,
                        Some(block),
                        "a phi comes after an instruction that is not one".to_string(),
                    ));
                }
            } else {
                seen_non_phi = true;
                // A phi's incoming values are read from the block that entered, so they are
                // checked against their own block below rather than against this position.
                for used in inst.uses() {
                    if (used.0 as usize) >= types.len() {
                        return Err(Violation::at(
                            DEFINED,
                            function,
                            Some(block),
                            format!("`%{}`", used.0),
                        ));
                    }
                }
            }
            match inst {
                Inst::Panic { message, .. } => {
                    let found = types[message.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", message.0, found.written()),
                        ));
                    }
                }
                Inst::Const { dst, value } => {
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        value.ty(),
                        function,
                        block,
                    )?;
                }
                Inst::Param { dst, index } => {
                    let Some(ty) = function.params.get(*index).cloned() else {
                        return Err(Violation::at(
                            DEFINED,
                            function,
                            Some(block),
                            format!("`%{}` names parameter {index}", dst.0),
                        ));
                    };
                    parameters += 1;
                    push_value(&mut types, &mut defined_in, *dst, ty, function, block)?;
                }
                Inst::Bin {
                    dst, op, lhs, rhs, ..
                } => {
                    let left = types[lhs.0 as usize].clone();
                    let right = types[rhs.0 as usize].clone();
                    if left != right || !op.takes(&left) {
                        let found = if left != right {
                            format!(
                                "`%{}` is a {} and `%{}` is a {}",
                                lhs.0,
                                left.written(),
                                rhs.0,
                                right.written()
                            )
                        } else {
                            format!("`%{}` is a {}", lhs.0, left.written())
                        };
                        return Err(Violation::at(OPERAND_TYPE, function, Some(block), found));
                    }
                    let result = op.result(&left);
                    push_value(&mut types, &mut defined_in, *dst, result, function, block)?;
                }
                Inst::Call {
                    dst,
                    function: callee,
                    args,
                    ..
                } => {
                    let Some(target) = module.functions.iter().find(|other| &other.name == callee)
                    else {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("`{callee}`"),
                        ));
                    };
                    if args.len() != target.params.len() {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!(
                                "`{callee}` takes {} {}",
                                target.params.len(),
                                plural_argument(target.params.len())
                            ),
                        ));
                    }
                    for (position, used) in args.iter().enumerate() {
                        let found = types[used.0 as usize].clone();
                        let wanted = target.params[position].clone();
                        if found != wanted {
                            return Err(Violation::at(
                                ARGUMENT_TYPE,
                                function,
                                Some(block),
                                format!("`{callee}` position {position}"),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        target.result.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Spawn {
                    dst,
                    function: callee,
                    ..
                } => {
                    // A spawn names a function the module declares and starts it with nothing, so
                    // the only thing to hold here is the identity the instruction defines: a
                    // `Task` of the function's own result type (`docs/ydi.md`).
                    let Some(target) = module.functions.iter().find(|other| &other.name == callee)
                    else {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("`{callee}`"),
                        ));
                    };
                    if !target.params.is_empty() {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!(
                                "`{callee}` takes {} {}",
                                target.params.len(),
                                plural_argument(target.params.len())
                            ),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Task(Box::new(target.result.clone())),
                        function,
                        block,
                    )?;
                }
                Inst::Join { value } => {
                    // A join waits for a task, so what it takes is a `Task` and nothing else. What
                    // the join answers is a `Unit` the lowering writes beside it, so this
                    // instruction defines no value.
                    let found = types[value.0 as usize].clone();
                    if !matches!(found, Type::Task(_)) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                }
                Inst::Print { values: printed } => {
                    // The source `print` writes a number, a `Bool`, a `String` or a `List<Int64>`
                    // and nothing else, so a module that prints an optional, a tuple, a struct, an
                    // enum or a unit is refused here rather than printing a value the source could
                    // not.
                    for used in printed {
                        let found = types[used.0 as usize].clone();
                        if !matches!(found, Type::I64 | Type::F64 | Type::Bool | Type::String)
                            && found != Type::List(Box::new(Type::I64))
                        {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                }
                Inst::Build { dst, name, fields } => {
                    let Some(definition) = module.structs.iter().find(|other| &other.name == name)
                    else {
                        return Err(Violation::at(
                            STRUCT,
                            function,
                            Some(block),
                            format!("`{name}`"),
                        ));
                    };
                    if fields.len() != definition.fields.len() {
                        return Err(Violation::at(
                            STRUCT,
                            function,
                            Some(block),
                            format!(
                                "`{name}` is built from {} {}, and it declares {} {}",
                                fields.len(),
                                plural(fields.len()),
                                definition.fields.len(),
                                plural(definition.fields.len())
                            ),
                        ));
                    }
                    for (position, used) in fields.iter().enumerate() {
                        let found = types[used.0 as usize].clone();
                        let wanted = definition.fields[position].1.clone();
                        if found != wanted {
                            return Err(Violation::at(
                                STRUCT,
                                function,
                                Some(block),
                                format!("`{name}` field {position}"),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Struct(name.clone()),
                        function,
                        block,
                    )?;
                }
                Inst::Field { dst, value, index } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Struct(name) = &found else {
                        return Err(Violation::at(
                            STRUCT,
                            function,
                            Some(block),
                            format!(
                                "`%{}` has type {}, and a field is read from a struct",
                                value.0,
                                found.written()
                            ),
                        ));
                    };
                    let Some(definition) = module.structs.iter().find(|other| &other.name == name)
                    else {
                        return Err(Violation::at(
                            STRUCT,
                            function,
                            Some(block),
                            format!("`{name}`"),
                        ));
                    };
                    let Some((_, ty)) = definition.fields.get(*index) else {
                        return Err(Violation::at(
                            STRUCT,
                            function,
                            Some(block),
                            format!(
                                "`{name}` has no field at position {index}, and it declares {} {}",
                                definition.fields.len(),
                                plural(definition.fields.len())
                            ),
                        ));
                    };
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Func { dst, ty, name } => {
                    let Type::Function(inputs, output) = ty else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a function of {}", ty.written()),
                        ));
                    };
                    let Some(declared) = module.functions.iter().find(|other| &other.name == name)
                    else {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("`{name}`, which the module does not declare"),
                        ));
                    };
                    if declared.params != *inputs || declared.result != **output {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!(
                                "`{name}`, whose signature is ({}) -> {}",
                                declared
                                    .params
                                    .iter()
                                    .map(Type::written)
                                    .collect::<Vec<String>>()
                                    .join(", "),
                                declared.result.written()
                            ),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Closure {
                    dst,
                    ty,
                    name,
                    captures,
                } => {
                    let Type::Function(inputs, output) = ty else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a closure of {}", ty.written()),
                        ));
                    };
                    let Some(declared) = module.functions.iter().find(|other| &other.name == name)
                    else {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("`{name}`, which the module does not declare"),
                        ));
                    };
                    // The lifted function takes the captured values first and the value's own
                    // parameters after them, and answers what the value answers.
                    let mut expected: Vec<Type> = Vec::new();
                    for used in captures {
                        expected.push(types[used.0 as usize].clone());
                    }
                    expected.extend(inputs.iter().cloned());
                    if declared.params != expected || declared.result != **output {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!(
                                "`{name}`, whose signature is ({}) -> {}",
                                declared
                                    .params
                                    .iter()
                                    .map(Type::written)
                                    .collect::<Vec<String>>()
                                    .join(", "),
                                declared.result.written()
                            ),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::CallValue {
                    dst,
                    ty,
                    callee,
                    args,
                    offset: _,
                    line: _,
                } => {
                    let found = types[callee.0 as usize].clone();
                    let Type::Function(inputs, output) = found else {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", callee.0, found.written()),
                        ));
                    };
                    if inputs.len() != args.len() {
                        return Err(Violation::at(
                            CALL,
                            function,
                            Some(block),
                            format!("{} arguments and {} parameters", args.len(), inputs.len()),
                        ));
                    }
                    for (position, used) in args.iter().enumerate() {
                        let found = types[used.0 as usize].clone();
                        if found != inputs[position] {
                            return Err(Violation::at(
                                ARGUMENT_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                    if *ty != *output {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a value called as {}", ty.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Set { dst, ty, values } => {
                    let Type::Set(element) = ty else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a set of {}", ty.written()),
                        ));
                    };
                    for used in values {
                        let found = types[used.0 as usize].clone();
                        if &found != element.as_ref() {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::SetHas { dst, set, value } => {
                    let found = types[set.0 as usize].clone();
                    let Type::Set(element) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", set.0, found.written()),
                        ));
                    };
                    let wanted = types[value.0 as usize].clone();
                    if wanted != *element {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, wanted.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Bool,
                        function,
                        block,
                    )?;
                }
                Inst::SetValues { dst, set } => {
                    let found = types[set.0 as usize].clone();
                    let Type::Set(element) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", set.0, found.written()),
                        ));
                    };
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::List(element),
                        function,
                        block,
                    )?;
                }
                Inst::Map {
                    dst,
                    ty,
                    keys,
                    values,
                } => {
                    let Type::Map(key_ty, value_ty) = ty else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a map of {}", ty.written()),
                        ));
                    };
                    if keys.len() != values.len() {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("{} keys and {} values", keys.len(), values.len()),
                        ));
                    }
                    for used in keys {
                        let found = types[used.0 as usize].clone();
                        if &found != key_ty.as_ref() {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!(
                                    "`%{}` is a {}, and this is a key",
                                    used.0,
                                    found.written()
                                ),
                            ));
                        }
                    }
                    for used in values {
                        let found = types[used.0 as usize].clone();
                        if &found != value_ty.as_ref() {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::MapGet { dst, ty, map, key } => {
                    let found = types[map.0 as usize].clone();
                    let Type::Map(key_ty, value_ty) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", map.0, found.written()),
                        ));
                    };
                    let key_found = types[key.0 as usize].clone();
                    if key_found != *key_ty {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", key.0, key_found.written()),
                        ));
                    }
                    if ty != &Type::Optional(value_ty.clone()) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a value read as {}", ty.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::MapHas { dst, map, key } => {
                    let found = types[map.0 as usize].clone();
                    let Type::Map(key_ty, _) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", map.0, found.written()),
                        ));
                    };
                    let key_found = types[key.0 as usize].clone();
                    if key_found != *key_ty {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", key.0, key_found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Bool,
                        function,
                        block,
                    )?;
                }
                Inst::MapKeys { dst, map } | Inst::MapValues { dst, map } => {
                    let found = types[map.0 as usize].clone();
                    let Type::Map(key_ty, value_ty) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", map.0, found.written()),
                        ));
                    };
                    let element = if matches!(inst, Inst::MapKeys { .. }) {
                        key_ty
                    } else {
                        value_ty
                    };
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::List(element),
                        function,
                        block,
                    )?;
                }
                Inst::Range { dst, from, to } => {
                    for used in [from, to] {
                        let found = types[used.0 as usize].clone();
                        if found != Type::I64 {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Range,
                        function,
                        block,
                    )?;
                }
                Inst::RangeFrom { dst, value } | Inst::RangeTo { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if found != Type::Range {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::I64,
                        function,
                        block,
                    )?;
                }
                Inst::List { dst, ty, values } => {
                    let Type::List(element) = ty else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a list of {}", ty.written()),
                        ));
                    };
                    for used in values {
                        let found = types[used.0 as usize].clone();
                        if &found != element.as_ref() {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", used.0, found.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Length { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if !matches!(found, Type::List(_) | Type::Map(_, _) | Type::Set(_)) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::I64,
                        function,
                        block,
                    )?;
                }
                Inst::TextLength { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::I64,
                        function,
                        block,
                    )?;
                }
                Inst::TextByte {
                    dst,
                    text,
                    position,
                } => {
                    let found = types[text.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", text.0, found.written()),
                        ));
                    }
                    let index = types[position.0 as usize].clone();
                    if index != Type::I64 {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", position.0, index.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::I64,
                        function,
                        block,
                    )?;
                }
                Inst::FloatParse { dst, text } => {
                    let found = types[text.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", text.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Optional(Box::new(Type::F64)),
                        function,
                        block,
                    )?;
                }
                Inst::FloatText { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if found != Type::F64 {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::String,
                        function,
                        block,
                    )?;
                }
                Inst::IntText { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if found != Type::I64 {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::String,
                        function,
                        block,
                    )?;
                }
                Inst::ReadBytes { dst, path } => {
                    let found = types[path.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", path.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Optional(Box::new(Type::List(Box::new(Type::I64)))),
                        function,
                        block,
                    )?;
                }
                Inst::Open { dst, path, .. } => {
                    let found = types[path.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", path.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::File,
                        function,
                        block,
                    )?;
                }
                Inst::ReadText { dst, file } => {
                    let found = types[file.0 as usize].clone();
                    if found != Type::File {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", file.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::String,
                        function,
                        block,
                    )?;
                }
                Inst::WriteText { file, text } => {
                    let held = types[file.0 as usize].clone();
                    if held != Type::File {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", file.0, held.written()),
                        ));
                    }
                    let found = types[text.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", text.0, found.written()),
                        ));
                    }
                }
                Inst::WriteBytes { file, bytes } => {
                    let held = types[file.0 as usize].clone();
                    if held != Type::File {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", file.0, held.written()),
                        ));
                    }
                    let found = types[bytes.0 as usize].clone();
                    let wanted = Type::List(Box::new(Type::I64));
                    if found != wanted {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", bytes.0, found.written()),
                        ));
                    }
                }
                Inst::Release { file, .. } => {
                    let found = types[file.0 as usize].clone();
                    if found != Type::File {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", file.0, found.written()),
                        ));
                    }
                }
                Inst::TextSlice {
                    dst,
                    text,
                    from,
                    to,
                } => {
                    let found = types[text.0 as usize].clone();
                    if found != Type::String {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", text.0, found.written()),
                        ));
                    }
                    for bound in [from, to] {
                        let index = types[bound.0 as usize].clone();
                        if index != Type::I64 {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", bound.0, index.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::String,
                        function,
                        block,
                    )?;
                }
                Inst::Subsequence {
                    dst,
                    ty,
                    list,
                    from,
                    to,
                } => {
                    let found = types[list.0 as usize].clone();
                    let Type::List(element) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", list.0, found.written()),
                        ));
                    };
                    for bound in [from, to] {
                        let bound_ty = types[bound.0 as usize].clone();
                        if bound_ty != Type::I64 {
                            return Err(Violation::at(
                                OPERAND_TYPE,
                                function,
                                Some(block),
                                format!("`%{}` is a {}", bound.0, bound_ty.written()),
                            ));
                        }
                    }
                    // A copy of a range of a list is a list of the same values: a module that says
                    // otherwise is refused rather than left for a target to decide what it means.
                    if *ty != Type::List(element) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a subsequence of {}", ty.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::At { dst, value, index } => {
                    let found = types[value.0 as usize].clone();
                    let Type::List(element) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    };
                    let position = types[index.0 as usize].clone();
                    if position != Type::I64 {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", index.0, position.written()),
                        ));
                    }
                    let element = (*element).clone();
                    push_value(&mut types, &mut defined_in, *dst, element, function, block)?;
                }
                Inst::Append {
                    dst,
                    value,
                    element,
                    ..
                } => {
                    let found = types[value.0 as usize].clone();
                    let Type::List(inside) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    };
                    let added = types[element.0 as usize].clone();
                    if added != *inside {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", element.0, added.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::List(inside),
                        function,
                        block,
                    )?;
                }
                Inst::Tuple { dst, values } => {
                    if values.is_empty() {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            "a tuple of no values".to_string(),
                        ));
                    }
                    let elements: Vec<Type> = values
                        .iter()
                        .map(|value| types[value.0 as usize].clone())
                        .collect();
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Tuple(elements),
                        function,
                        block,
                    )?;
                }
                Inst::Element { dst, value, index } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Tuple(elements) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    };
                    let Some(ty) = elements.get(*index) else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!(
                                "`%{}` has {} values and this reads position {index}",
                                value.0,
                                elements.len()
                            ),
                        ));
                    };
                    let ty = ty.clone();
                    push_value(&mut types, &mut defined_in, *dst, ty, function, block)?;
                }
                Inst::Some { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Optional(Box::new(found)),
                        function,
                        block,
                    )?;
                }
                Inst::None { dst, ty } => {
                    if !matches!(ty, Type::Optional(_)) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("a `none` of {}", ty.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::IsSome { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if !matches!(found, Type::Optional(_)) {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Bool,
                        function,
                        block,
                    )?;
                }
                Inst::Unwrap { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Optional(inner) = found else {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!(
                                "`%{}` is a {}, and a value is read from an optional",
                                value.0,
                                found.written()
                            ),
                        ));
                    };
                    push_value(&mut types, &mut defined_in, *dst, *inner, function, block)?;
                }
                Inst::Convert { dst, value, to } => {
                    let found = types[value.0 as usize].clone();
                    let numeric = matches!(found, Type::I64 | Type::F64)
                        && matches!(to, Type::I64 | Type::F64);
                    if !numeric || found == *to {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!(
                                "`%{}` is a {} and the conversion is to {}",
                                value.0,
                                found.written(),
                                to.written()
                            ),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        to.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Not { dst, value } => {
                    let found = types[value.0 as usize].clone();
                    if found != Type::Bool {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", value.0, found.written()),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Bool,
                        function,
                        block,
                    )?;
                }
                Inst::Copy { dst, value } => {
                    let ty = types[value.0 as usize].clone();
                    push_value(&mut types, &mut defined_in, *dst, ty, function, block)?;
                }
                Inst::Phi { dst, ty, incoming } => {
                    phis.push(Phi {
                        block,
                        dst: *dst,
                        ty: ty.clone(),
                        incoming,
                    });
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        ty.clone(),
                        function,
                        block,
                    )?;
                }
                Inst::Case {
                    dst,
                    enumeration,
                    case,
                    fields,
                } => {
                    let Some(definition) =
                        module.enums.iter().find(|other| &other.name == enumeration)
                    else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}`"),
                        ));
                    };
                    let Some((_, wanted)) = definition.cases.iter().find(|(name, _)| name == case)
                    else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}` has no case `{case}`"),
                        ));
                    };
                    if fields.len() != wanted.len() {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!(
                                "`{case}` is built from {} {}, and it declares {} {}",
                                fields.len(),
                                plural(fields.len()),
                                wanted.len(),
                                plural(wanted.len())
                            ),
                        ));
                    }
                    for (position, used) in fields.iter().enumerate() {
                        let found = types[used.0 as usize].clone();
                        if found != wanted[position] {
                            return Err(Violation::at(
                                ENUM,
                                function,
                                Some(block),
                                format!("`{case}` field {position} has type {}", found.written()),
                            ));
                        }
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Enum(enumeration.clone()),
                        function,
                        block,
                    )?;
                }
                Inst::IsCase { dst, value, case } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Enum(enumeration) = &found else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!(
                                "`%{}` has type {}, and a case is tested on an enum",
                                value.0,
                                found.written()
                            ),
                        ));
                    };
                    let Some(definition) =
                        module.enums.iter().find(|other| &other.name == enumeration)
                    else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}`"),
                        ));
                    };
                    if !definition.cases.iter().any(|(name, _)| name == case) {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}` has no case `{case}`"),
                        ));
                    }
                    push_value(
                        &mut types,
                        &mut defined_in,
                        *dst,
                        Type::Bool,
                        function,
                        block,
                    )?;
                }
                Inst::CaseField {
                    dst,
                    value,
                    case,
                    index,
                } => {
                    let found = types[value.0 as usize].clone();
                    let Type::Enum(enumeration) = &found else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!(
                                "`%{}` has type {}, and a field is read from a case",
                                value.0,
                                found.written()
                            ),
                        ));
                    };
                    let Some(definition) =
                        module.enums.iter().find(|other| &other.name == enumeration)
                    else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}`"),
                        ));
                    };
                    let Some((_, declared)) =
                        definition.cases.iter().find(|(name, _)| name == case)
                    else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!("`{enumeration}` has no case `{case}`"),
                        ));
                    };
                    let Some(ty) = declared.get(*index) else {
                        return Err(Violation::at(
                            ENUM,
                            function,
                            Some(block),
                            format!(
                                "`{enumeration}` case `{case}` has no field at position {index}, and it declares {} {}",
                                declared.len(),
                                plural(declared.len())
                            ),
                        ));
                    };
                    let ty = ty.clone();
                    push_value(&mut types, &mut defined_in, *dst, ty, function, block)?;
                }
                Inst::Jump { target } => {
                    check_block(*target, function, block)?;
                }
                Inst::Branch {
                    cond,
                    then_block,
                    else_block,
                } => {
                    let found = types[cond.0 as usize].clone();
                    if found != Type::Bool {
                        return Err(Violation::at(
                            OPERAND_TYPE,
                            function,
                            Some(block),
                            format!("`%{}` is a {}", cond.0, found.written()),
                        ));
                    }
                    check_block(*then_block, function, block)?;
                    check_block(*else_block, function, block)?;
                }
                // A trap takes nothing and goes nowhere: it ends the block it is in, and what
                // follows from it is the run that stops there.
                Inst::Trap { .. } => {}
                Inst::Return { value } => {
                    let found = match value {
                        Some(value) => types[value.0 as usize].clone(),
                        None => Type::Unit,
                    };
                    if found != function.result {
                        return Err(Violation::at(
                            RETURN,
                            function,
                            Some(block),
                            format!("the return is a {}", found.written()),
                        ));
                    }
                }
            }
        }
    }
    // Which blocks can enter each block, which is what a phi must answer for.
    let mut predecessors: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
    for block in &function.blocks {
        for target in successors(block) {
            predecessors.entry(target).or_default().push(block.id);
        }
    }
    for Phi {
        block,
        dst,
        ty,
        incoming,
    } in phis
    {
        let mut from: Vec<BlockId> = incoming.iter().map(|(from, _)| *from).collect();
        let mut wanted = predecessors.get(&block.id).cloned().unwrap_or_default();
        from.sort_by_key(|id| id.0);
        wanted.sort_by_key(|id| id.0);
        if from != wanted {
            return Err(Violation::at(
                PHI,
                function,
                Some(block),
                format!(
                    "`%{}` is entered from {} blocks and names {}",
                    dst.0,
                    wanted.len(),
                    from.len()
                ),
            ));
        }
        for (from, value) in incoming {
            if defined_in.get(value.0 as usize) != Some(from) {
                return Err(Violation::at(
                    PHI,
                    function,
                    Some(block),
                    format!(
                        "`%{}` from block {}, where it is not defined",
                        value.0, from.0
                    ),
                ));
            }
            let found = types[value.0 as usize].clone();
            if found != ty {
                return Err(Violation::at(
                    PHI,
                    function,
                    Some(block),
                    format!("`%{}` is a {}", value.0, found.written()),
                ));
            }
        }
    }
    if parameters != function.params.len() {
        return Err(Violation::at(
            DEFINED,
            function,
            None,
            format!(
                "{} parameters, {} defined",
                function.params.len(),
                parameters
            ),
        ));
    }
    Ok(())
}

/// A `phi` the validator has read and has yet to check against the blocks that enter its block.
struct Phi<'a> {
    block: &'a Block,
    dst: ValueId,
    ty: Type,
    incoming: &'a Vec<(BlockId, ValueId)>,
}

/// `argument` or `arguments`, by the count.
fn plural_argument(count: usize) -> &'static str {
    if count == 1 {
        "argument"
    } else {
        "arguments"
    }
}

/// `field` or `fields`, by the count, so a message a person reads is a sentence.
fn plural(count: usize) -> &'static str {
    if count == 1 {
        "field"
    } else {
        "fields"
    }
}

/// The blocks a block can go to, in order.
fn successors(block: &Block) -> Vec<BlockId> {
    match block.insts.last() {
        Some(Inst::Jump { target }) => vec![*target],
        Some(Inst::Branch {
            then_block,
            else_block,
            ..
        }) => vec![*then_block, *else_block],
        _ => Vec::new(),
    }
}

fn push_value(
    types: &mut Vec<Type>,
    defined_in: &mut Vec<BlockId>,
    dst: ValueId,
    ty: Type,
    function: &Function,
    block: &Block,
) -> Result<(), Violation> {
    if dst.0 as usize != types.len() {
        return Err(Violation::at(
            ONE_DEFINITION,
            function,
            Some(block),
            format!("`%{}` where `%{}` comes next", dst.0, types.len()),
        ));
    }
    types.push(ty);
    defined_in.push(block.id);
    Ok(())
}

fn check_block(target: BlockId, function: &Function, block: &Block) -> Result<(), Violation> {
    if function.blocks.iter().any(|other| other.id == target) {
        return Ok(());
    }
    Err(Violation::at(
        ONE_DEFINITION,
        function,
        Some(block),
        format!("block {}", target.0),
    ))
}

#[cfg(test)]
pub(crate) fn kind(inst: &Inst) -> &'static str {
    match inst {
        Inst::Const { .. } => "const",
        Inst::Bin { .. } => "bin",
        Inst::Param { .. } => "param",
        Inst::Call { .. } => "call",
        Inst::Spawn { .. } => "spawn",
        Inst::Join { .. } => "join",
        Inst::Print { .. } => "print",
        Inst::Copy { .. } => "copy",
        Inst::Build { .. } => "build",
        Inst::Field { .. } => "field",
        Inst::List { .. } => "list",
        Inst::Length { .. } => "length",
        Inst::TextLength { .. } => "text_length",
        Inst::TextByte { .. } => "text_byte",
        Inst::ReadBytes { .. } => "read_bytes",
        Inst::Open { .. } => "open",
        Inst::ReadText { .. } => "read_text",
        Inst::WriteText { .. } => "write_text",
        Inst::WriteBytes { .. } => "write_bytes",
        Inst::Release { .. } => "release",
        Inst::IntText { .. } => "int_text",
        Inst::FloatText { .. } => "float_text",
        Inst::FloatParse { .. } => "float_parse",
        Inst::TextSlice { .. } => "text_slice",
        Inst::At { .. } => "at",
        Inst::Subsequence { .. } => "subsequence",
        Inst::Append { .. } => "append",
        Inst::Set { .. } => "set",
        Inst::Func { .. } => "func",
        Inst::Closure { .. } => "closure",
        Inst::CallValue { .. } => "call_value",
        Inst::SetHas { .. } => "set_has",
        Inst::SetValues { .. } => "set_values",
        Inst::Map { .. } => "map",
        Inst::MapGet { .. } => "map_get",
        Inst::MapHas { .. } => "map_has",
        Inst::MapKeys { .. } => "map_keys",
        Inst::MapValues { .. } => "map_values",
        Inst::Range { .. } => "range",
        Inst::RangeFrom { .. } => "range_from",
        Inst::RangeTo { .. } => "range_to",
        Inst::Tuple { .. } => "tuple",
        Inst::Element { .. } => "element",
        Inst::Some { .. } => "some",
        Inst::None { .. } => "none",
        Inst::IsSome { .. } => "is_some",
        Inst::Unwrap { .. } => "unwrap",
        Inst::Convert { .. } => "convert",
        Inst::Not { .. } => "not",
        Inst::Case { .. } => "case",
        Inst::IsCase { .. } => "is_case",
        Inst::CaseField { .. } => "case_field",
        Inst::Phi { .. } => "phi",
        Inst::Jump { .. } => "jump",
        Inst::Branch { .. } => "branch",
        Inst::Trap { .. } => "trap",
        Inst::Panic { .. } => "panic",
        Inst::Return { .. } => "return",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(dst: u32, value: i64) -> Inst {
        Inst::Const {
            dst: ValueId(dst),
            value: Constant::Int(value),
        }
    }

    /// `fn add(a: Int64, b: Int64) -> Int64 { return a + b; }`, written in YIR.
    fn add_function() -> Function {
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

    /// A loop that carries two variables, written in YIR: the source is
    /// `fn sum(n: Int64) -> Int64` with `total = 0`, `i = 0` and `while (i < n)` adding `i` to
    /// `total`, and the header's two phis are those two variables, each naming the value the block
    /// was entered with.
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

    /// `fn main() -> Unit { print(add(1, 2)); }`, written in YIR: the shape a lowering produces.
    fn module() -> Module {
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![
                add_function(),
                Function {
                    captures: 0,
                    name: "main".to_string(),
                    params: Vec::new(),
                    result: Type::Unit,
                    scopes: vec![None],
                    variables: Vec::new(),
                    blocks: vec![Block {
                        id: BlockId(0),
                        lines: Vec::new(),
                        spans: Vec::new(),
                        scopes: Vec::new(),
                        insts: vec![
                            constant(0, 1),
                            constant(1, 2),
                            Inst::Call {
                                dst: ValueId(2),
                                function: "add".to_string(),
                                args: vec![ValueId(0), ValueId(1)],
                                offset: 0,
                                line: 1,
                            },
                            Inst::Print {
                                values: vec![ValueId(2)],
                            },
                            Inst::Return { value: None },
                        ],
                    }],
                },
            ],
        }
    }

    #[test]
    fn a_module_the_lowering_would_produce_is_valid() {
        assert_eq!(validate(&module()), Ok(()));
    }

    /// `enum Shape { Dot, Circle(Int64) }` and a function that builds `Circle(1)`.
    fn enum_module() -> Module {
        Module {
            structs: Vec::new(),
            enums: vec![EnumDef {
                name: "Shape".to_string(),
                cases: vec![
                    ("Dot".to_string(), Vec::new()),
                    ("Circle".to_string(), vec![Type::I64]),
                ],
            }],
            functions: vec![Function {
                captures: 0,
                name: "main".to_string(),
                params: Vec::new(),
                result: Type::I64,
                scopes: vec![None],
                variables: Vec::new(),
                blocks: vec![Block {
                    id: BlockId(0),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts: vec![
                        constant(0, 1),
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
    fn a_case_built_tested_and_read_is_valid() {
        assert_eq!(validate(&enum_module()), Ok(()));
    }

    #[test]
    fn an_enum_that_declares_a_case_twice_is_refused() {
        // A case is reached by its name, so a second declaration of one name would be answered by
        // the first and never be seen again.
        let mut broken = enum_module();
        broken.enums[0]
            .cases
            .push(("Circle".to_string(), vec![Type::Bool]));
        assert_eq!(validate(&broken).unwrap_err().rule, ENUM);
    }

    #[test]
    fn a_case_the_enum_does_not_declare_is_refused() {
        let mut broken = enum_module();
        if let Inst::Case { case, .. } = &mut broken.functions[0].blocks[0].insts[1] {
            *case = "Square".to_string();
        }
        assert_eq!(validate(&broken).unwrap_err().rule, ENUM);
    }

    #[test]
    fn a_case_built_from_the_wrong_number_of_fields_is_refused() {
        let mut broken = enum_module();
        if let Inst::Case { fields, .. } = &mut broken.functions[0].blocks[0].insts[1] {
            fields.clear();
        }
        assert_eq!(validate(&broken).unwrap_err().rule, ENUM);
    }

    #[test]
    fn a_case_tested_on_something_that_is_not_an_enum_is_refused() {
        let mut broken = enum_module();
        broken.functions[0].blocks[0].insts[2] = Inst::IsCase {
            dst: ValueId(2),
            value: ValueId(0),
            case: "Circle".to_string(),
        };
        assert_eq!(validate(&broken).unwrap_err().rule, ENUM);
    }

    #[test]
    fn a_loop_that_carries_a_value_is_valid() {
        assert_eq!(
            validate(&Module {
                structs: Vec::new(),
                enums: Vec::new(),
                functions: vec![sum_function()],
            }),
            Ok(())
        );
    }

    #[test]
    fn a_phi_after_another_instruction_is_refused() {
        let mut broken = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![sum_function()],
        };
        broken.functions[0].blocks[2].insts.insert(
            1,
            Inst::Phi {
                dst: ValueId(9),
                ty: Type::I64,
                incoming: Vec::new(),
            },
        );
        assert_eq!(validate(&broken).unwrap_err().rule, PHI);
    }

    #[test]
    fn a_phi_that_does_not_answer_every_block_that_enters_it_is_refused() {
        let mut broken = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![sum_function()],
        };
        broken.functions[0].blocks[1].insts[0] = Inst::Phi {
            dst: ValueId(3),
            ty: Type::I64,
            incoming: vec![(BlockId(0), ValueId(1))],
        };
        assert_eq!(validate(&broken).unwrap_err().rule, PHI);
    }

    #[test]
    fn a_phi_whose_value_is_not_defined_where_it_says_is_refused() {
        let mut broken = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![sum_function()],
        };
        broken.functions[0].blocks[1].insts[0] = Inst::Phi {
            dst: ValueId(3),
            ty: Type::I64,
            incoming: vec![(BlockId(0), ValueId(1)), (BlockId(2), ValueId(2))],
        };
        assert_eq!(validate(&broken).unwrap_err().rule, PHI);
    }

    #[test]
    fn a_phi_of_a_type_its_values_are_not_is_refused() {
        // `fn flag() -> Bool`: a phi that says it is a Bool over an Int64 value, and nothing else
        // in the function disagrees, so the phi's own rule is what refuses it.
        let broken = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
                captures: 0,
                name: "flag".to_string(),
                params: Vec::new(),
                result: Type::Bool,
                scopes: vec![None],
                variables: Vec::new(),
                blocks: vec![
                    Block {
                        id: BlockId(0),
                        lines: Vec::new(),
                        spans: Vec::new(),
                        scopes: Vec::new(),
                        insts: vec![constant(0, 1), Inst::Jump { target: BlockId(1) }],
                    },
                    Block {
                        id: BlockId(1),
                        lines: Vec::new(),
                        spans: Vec::new(),
                        scopes: Vec::new(),
                        insts: vec![
                            Inst::Phi {
                                dst: ValueId(1),
                                ty: Type::Bool,
                                incoming: vec![(BlockId(0), ValueId(0))],
                            },
                            Inst::Return {
                                value: Some(ValueId(1)),
                            },
                        ],
                    },
                ],
            }],
        };
        assert_eq!(validate(&broken).unwrap_err().rule, PHI);
    }

    #[test]
    fn a_block_that_does_not_end_is_refused() {
        let mut broken = module();
        broken.functions[0].blocks[0].insts.pop();
        assert_eq!(validate(&broken).unwrap_err().rule, TERMINATOR);
    }

    #[test]
    fn an_instruction_after_the_terminator_is_refused() {
        let mut broken = module();
        broken.functions[0].blocks[0].insts.push(constant(3, 7));
        assert_eq!(validate(&broken).unwrap_err().rule, TERMINATOR);
    }

    #[test]
    fn a_print_of_a_value_defined_after_it_is_refused() {
        let mut broken = module();
        broken.functions[1].blocks[0].insts = vec![
            constant(0, 1),
            Inst::Print {
                values: vec![ValueId(1)],
            },
            Inst::Return { value: None },
        ];
        assert_eq!(validate(&broken).unwrap_err().rule, DEFINED);
    }

    #[test]
    fn a_use_before_its_definition_is_refused() {
        let mut broken = module();
        broken.functions[0].blocks[0].insts = vec![
            Inst::Bin {
                in_place: false,
                dst: ValueId(0),
                op: Op::Add,
                lhs: ValueId(0),
                rhs: ValueId(1),
            },
            Inst::Return {
                value: Some(ValueId(0)),
            },
        ];
        assert_eq!(validate(&broken).unwrap_err().rule, DEFINED);
    }

    #[test]
    fn a_value_defined_twice_or_out_of_order_is_refused() {
        let mut broken = module();
        broken.functions[1].blocks[0].insts[1] = constant(0, 2);
        assert_eq!(validate(&broken).unwrap_err().rule, ONE_DEFINITION);
    }

    #[test]
    fn a_jump_to_a_block_the_function_does_not_have_is_refused() {
        let mut broken = module();
        *broken.functions[1].blocks[0].insts.last_mut().unwrap() =
            Inst::Jump { target: BlockId(9) };
        assert_eq!(validate(&broken).unwrap_err().rule, ONE_DEFINITION);
    }

    #[test]
    fn an_operation_on_a_value_of_the_wrong_type_is_refused() {
        let mut broken = module();
        broken.functions[0].params = vec![Type::I64, Type::Bool];
        assert_eq!(validate(&broken).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn a_call_to_a_function_the_module_does_not_have_is_refused() {
        let mut broken = module();
        broken.functions[1].blocks[0].insts[2] = Inst::Call {
            dst: ValueId(2),
            function: "subtract".to_string(),
            args: vec![ValueId(0), ValueId(1)],
            offset: 0,
            line: 1,
        };
        assert_eq!(validate(&broken).unwrap_err().rule, CALL);
    }

    #[test]
    fn a_call_with_the_wrong_number_of_arguments_is_refused() {
        let mut broken = module();
        broken.functions[1].blocks[0].insts[2] = Inst::Call {
            dst: ValueId(2),
            function: "add".to_string(),
            args: vec![ValueId(0)],
            offset: 0,
            line: 1,
        };
        assert_eq!(validate(&broken).unwrap_err().rule, CALL);
    }

    #[test]
    fn a_call_passing_the_wrong_type_is_refused() {
        let mut broken = module();
        broken.functions[1].blocks[0].insts[1] = Inst::Const {
            dst: ValueId(1),
            value: Constant::Bool(true),
        };
        assert_eq!(validate(&broken).unwrap_err().rule, ARGUMENT_TYPE);
    }

    #[test]
    fn a_return_of_the_wrong_type_is_refused() {
        let mut broken = module();
        *broken.functions[1].blocks[0].insts.last_mut().unwrap() = Inst::Return {
            value: Some(ValueId(0)),
        };
        assert_eq!(validate(&broken).unwrap_err().rule, RETURN);
    }

    /// `fn lists() -> Unit` with a list built, counted, read and grown: the shapes a lowering of
    /// a list produces, written by hand so each rule below can break one of them.
    fn list_function() -> Function {
        Function {
            captures: 0,
            name: "lists".to_string(),
            params: Vec::new(),
            result: Type::Unit,
            scopes: vec![None],
            variables: Vec::new(),
            blocks: vec![Block {
                id: BlockId(0),
                lines: Vec::new(),
                spans: Vec::new(),
                scopes: Vec::new(),
                insts: vec![
                    constant(0, 1),
                    constant(1, 2),
                    Inst::List {
                        dst: ValueId(2),
                        ty: Type::List(Box::new(Type::I64)),
                        values: vec![ValueId(0), ValueId(1)],
                    },
                    Inst::Length {
                        dst: ValueId(3),
                        value: ValueId(2),
                    },
                    constant(4, 0),
                    Inst::At {
                        dst: ValueId(5),
                        value: ValueId(2),
                        index: ValueId(4),
                    },
                    constant(6, 3),
                    Inst::Append {
                        dst: ValueId(7),
                        value: ValueId(2),
                        element: ValueId(6),
                        in_place: false,
                    },
                    Inst::Print {
                        values: vec![ValueId(3), ValueId(5)],
                    },
                    Inst::Return { value: None },
                ],
            }],
        }
    }

    fn list_module() -> Module {
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![list_function()],
        }
    }

    #[test]
    fn a_list_built_counted_read_and_grown_is_valid() {
        assert_eq!(validate(&list_module()), Ok(()));
    }

    #[test]
    fn a_list_of_no_values_is_valid_when_it_says_what_it_holds() {
        // `[]` with a stated element type is the empty list, and it is a list a `for` walks zero
        // times: the type is what makes its length and its positions mean something.
        let mut module = list_module();
        module.functions[0].blocks[0].insts[2] = Inst::List {
            dst: ValueId(2),
            ty: Type::List(Box::new(Type::I64)),
            values: Vec::new(),
        };
        assert_eq!(validate(&module), Ok(()));
        // A list instruction whose type is not a list type is refused rather than given one.
        module.functions[0].blocks[0].insts[2] = Inst::List {
            dst: ValueId(2),
            ty: Type::I64,
            values: Vec::new(),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn a_block_whose_lines_do_not_match_its_instructions_is_refused() {
        // A debug build maps an address back to a line, and it can only do that when every
        // instruction has one (part 31 §31.2). A module built by hand carries none and says so with
        // an empty list; a module that carries some and not one per instruction is refused.
        let mut module = module();
        module.functions[0].blocks[0].lines = vec![0; module.functions[0].blocks[0].insts.len()];
        module.functions[0].blocks[0].lines = vec![0; 4];
        assert_eq!(validate(&module), Ok(()));
        module.functions[0].blocks[0].lines = vec![0; 3];
        assert_eq!(validate(&module).unwrap_err().rule, LINES);
        module.functions[0].blocks[0].lines = Vec::new();
        assert_eq!(
            validate(&module),
            Ok(()),
            "no lines is a module with no source"
        );
    }

    #[test]
    fn a_list_whose_value_is_not_the_element_type_is_refused() {
        let mut module = list_module();
        module.functions[0].blocks[0].insts[1] = Inst::Const {
            dst: ValueId(1),
            value: Constant::Bool(true),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn a_length_of_something_that_is_not_a_list_is_refused() {
        let mut module = list_module();
        module.functions[0].blocks[0].insts[3] = Inst::Length {
            dst: ValueId(3),
            value: ValueId(0),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn a_position_read_from_something_that_is_not_a_list_is_refused() {
        let mut module = list_module();
        module.functions[0].blocks[0].insts[5] = Inst::At {
            dst: ValueId(5),
            value: ValueId(0),
            index: ValueId(4),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn a_position_that_is_not_a_number_is_refused() {
        let mut module = list_module();
        module.functions[0].blocks[0].insts[4] = Inst::Const {
            dst: ValueId(4),
            value: Constant::Bool(false),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    #[test]
    fn an_element_pushed_onto_a_list_of_another_type_is_refused() {
        let mut module = list_module();
        module.functions[0].blocks[0].insts[6] = Inst::Const {
            dst: ValueId(6),
            value: Constant::Bool(true),
        };
        assert_eq!(validate(&module).unwrap_err().rule, OPERAND_TYPE);
    }

    /// `fn one() -> Unit` whose one block is the instructions given, then a `return`.
    fn unit_function(mut insts: Vec<Inst>) -> Module {
        insts.push(Inst::Return { value: None });
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
                captures: 0,
                name: "one".to_string(),
                params: Vec::new(),
                result: Type::Unit,
                scopes: vec![None],
                variables: Vec::new(),
                blocks: vec![Block {
                    id: BlockId(0),
                    lines: Vec::new(),
                    spans: Vec::new(),
                    scopes: Vec::new(),
                    insts,
                }],
            }],
        }
    }

    // The shapes the operand rule covers and no other code does: the instructions that carry a code
    // of their own for a bad operand (`build`, `field`, `case`, `case_field`, a call, a return, a
    // phi) are checked under theirs.

    /// The rule a module breaks and the sentence it reports.
    fn refusal(module: &Module) -> (usize, String) {
        let violation = validate(module).expect_err("the module is refused");
        (violation.rule, violation.message)
    }

    #[test]
    fn a_not_of_something_that_is_not_a_bool_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Not {
                dst: ValueId(1),
                value: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_conversion_from_a_value_it_does_not_carry_is_refused() {
        let module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Str("x".to_string()),
            },
            Inst::Convert {
                dst: ValueId(1),
                value: ValueId(0),
                to: Type::I64,
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a String and the conversion is to Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn an_is_some_of_something_that_is_not_an_optional_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::IsSome {
                dst: ValueId(1),
                value: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn an_unwrap_of_something_that_is_not_an_optional_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Unwrap {
                dst: ValueId(1),
                value: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64, and a value is read from an optional): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_none_of_a_type_that_is_not_an_optional_is_refused() {
        let module = unit_function(vec![Inst::None {
            dst: ValueId(0),
            ty: Type::I64,
        }]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (a `none` of Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn an_element_of_something_that_is_not_a_tuple_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Element {
                dst: ValueId(1),
                value: ValueId(0),
                index: 0,
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_print_of_a_value_it_cannot_write_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Tuple {
                dst: ValueId(1),
                values: vec![ValueId(0)],
            },
            Inst::Print {
                values: vec![ValueId(1)],
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%1` is a (Int64)): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_tuple_of_no_values_is_refused() {
        let module = unit_function(vec![Inst::Tuple {
            dst: ValueId(0),
            values: Vec::new(),
        }]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (a tuple of no values): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_branch_on_something_that_is_not_a_bool_is_refused() {
        let module = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
                captures: 0,
                name: "one".to_string(),
                params: Vec::new(),
                result: Type::Unit,
                scopes: vec![None],
                variables: Vec::new(),
                blocks: vec![
                    Block {
                        id: BlockId(0),
                        lines: Vec::new(),
                        spans: Vec::new(),
                        scopes: Vec::new(),
                        insts: vec![
                            constant(0, 1),
                            Inst::Branch {
                                cond: ValueId(0),
                                then_block: BlockId(1),
                                else_block: BlockId(1),
                            },
                        ],
                    },
                    Block {
                        id: BlockId(1),
                        lines: Vec::new(),
                        spans: Vec::new(),
                        scopes: Vec::new(),
                        insts: vec![Inst::Return { value: None }],
                    },
                ],
            }],
        };
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_range_of_something_that_is_not_a_number_is_refused() {
        let module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Bool(true),
            },
            constant(1, 2),
            Inst::Range {
                dst: ValueId(2),
                from: ValueId(0),
                to: ValueId(1),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Bool): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_bound_read_from_something_that_is_not_a_range_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::RangeFrom {
                dst: ValueId(1),
                value: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (OPERAND_TYPE, "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool" .to_string())
        );
    }

    #[test]
    fn a_range_and_its_two_bounds_are_valid() {
        let module = unit_function(vec![
            constant(0, 1),
            constant(1, 3),
            Inst::Range {
                dst: ValueId(2),
                from: ValueId(0),
                to: ValueId(1),
            },
            Inst::RangeFrom {
                dst: ValueId(3),
                value: ValueId(2),
            },
            Inst::RangeTo {
                dst: ValueId(4),
                value: ValueId(2),
            },
            Inst::Print {
                values: vec![ValueId(3), ValueId(4)],
            },
        ]);
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_map_whose_keys_and_values_do_not_pair_off_is_refused() {
        let module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Str("a".to_string()),
            },
            constant(1, 1),
            Inst::Map {
                dst: ValueId(2),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::I64)),
                keys: vec![ValueId(0)],
                values: vec![ValueId(1), ValueId(1)],
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (1 keys and 2 values): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_map_of_no_entries_is_valid_when_it_says_what_it_holds() {
        let module = unit_function(vec![Inst::Map {
            dst: ValueId(0),
            ty: Type::Map(Box::new(Type::String), Box::new(Type::I64)),
            keys: Vec::new(),
            values: Vec::new(),
        }]);
        // `let m: Map<String, Int64> = [];` is a map of no entries, and the type it states is what
        // makes its length and its keys mean something.
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_key_that_is_not_the_key_type_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            constant(1, 2),
            Inst::Map {
                dst: ValueId(2),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::I64)),
                keys: vec![ValueId(0)],
                values: vec![ValueId(1)],
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%0` is a Int64, and this is a key): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_value_read_from_something_that_is_not_a_map_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Str("a".to_string()),
            },
            Inst::MapGet {
                dst: ValueId(2),
                ty: Type::Optional(Box::new(Type::I64)),
                map: ValueId(0),
                key: ValueId(1),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_map_value_that_is_not_the_value_type_is_refused() {
        let module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Str("a".to_string()),
            },
            constant(1, 1),
            Inst::Map {
                dst: ValueId(2),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                keys: vec![ValueId(0)],
                values: vec![ValueId(1)],
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%1` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_key_asked_of_something_that_is_not_a_map_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::MapHas {
                dst: ValueId(1),
                map: ValueId(0),
                key: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_map_and_its_keys_and_values_are_valid() {
        let module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Str("a".to_string()),
            },
            constant(1, 1),
            Inst::Map {
                dst: ValueId(2),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::I64)),
                keys: vec![ValueId(0)],
                values: vec![ValueId(1)],
            },
            Inst::MapGet {
                dst: ValueId(3),
                ty: Type::Optional(Box::new(Type::I64)),
                map: ValueId(2),
                key: ValueId(0),
            },
            Inst::MapHas {
                dst: ValueId(4),
                map: ValueId(2),
                key: ValueId(0),
            },
            Inst::MapKeys {
                dst: ValueId(5),
                map: ValueId(2),
            },
            Inst::MapValues {
                dst: ValueId(6),
                map: ValueId(2),
            },
            Inst::Length {
                dst: ValueId(7),
                value: ValueId(2),
            },
            Inst::Print {
                values: vec![ValueId(4), ValueId(7)],
            },
        ]);
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_set_of_no_values_is_valid_when_it_says_what_it_holds() {
        let module = unit_function(vec![Inst::Set {
            dst: ValueId(0),
            ty: Type::Set(Box::new(Type::I64)),
            values: Vec::new(),
        }]);
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_set_value_that_is_not_the_element_type_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::Set {
                dst: ValueId(1),
                ty: Type::Set(Box::new(Type::String)),
                values: vec![ValueId(0)],
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_value_asked_of_something_that_is_not_a_set_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::SetHas {
                dst: ValueId(1),
                set: ValueId(0),
                value: ValueId(0),
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`%0` is a Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_set_and_its_values_are_valid() {
        let module = unit_function(vec![
            constant(0, 1),
            constant(1, 2),
            Inst::Set {
                dst: ValueId(2),
                ty: Type::Set(Box::new(Type::I64)),
                values: vec![ValueId(0), ValueId(1), ValueId(0)],
            },
            Inst::SetHas {
                dst: ValueId(3),
                set: ValueId(2),
                value: ValueId(1),
            },
            Inst::SetValues {
                dst: ValueId(4),
                set: ValueId(2),
            },
            Inst::Length {
                dst: ValueId(5),
                value: ValueId(2),
            },
            Inst::Print {
                values: vec![ValueId(3), ValueId(5)],
            },
        ]);
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_function_value_of_a_signature_the_function_does_not_have_is_refused() {
        // `fn add(a: Int64, b: Int64) -> Int64` named as a `(Bool) -> Int64`.
        let mut module = unit_function(vec![Inst::Func {
            dst: ValueId(0),
            ty: Type::Function(vec![Type::Bool], Box::new(Type::I64)),
            name: "add".to_string(),
        }]);
        module.functions.push(add_function());
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`add`, whose signature is (Int64, Int64) -> Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_function_value_of_a_name_the_module_does_not_declare_is_refused() {
        let module = unit_function(vec![Inst::Func {
            dst: ValueId(0),
            ty: Type::Function(vec![Type::I64, Type::I64], Box::new(Type::I64)),
            name: "subtract".to_string(),
        }]);
        assert_eq!(
            refusal(&module),
            (
                CALL,
                "function `one`, block 0 (`subtract`, which the module does not declare): a call or a spawn names a function the module declares and passes the number of arguments it takes".to_string()
            )
        );
    }

    #[test]
    fn a_call_through_a_value_that_is_not_a_function_is_refused() {
        let module = unit_function(vec![
            constant(0, 1),
            Inst::CallValue {
                dst: ValueId(1),
                ty: Type::I64,
                callee: ValueId(0),
                args: vec![ValueId(0)],
                offset: 0,
                line: 0,
            },
        ]);
        assert_eq!(
            refusal(&module),
            (
                CALL,
                "function `one`, block 0 (`%0` is a Int64): a call or a spawn names a function the module declares and passes the number of arguments it takes".to_string()
            )
        );
    }

    #[test]
    fn a_call_through_a_value_with_the_wrong_number_of_arguments_is_refused() {
        let mut module = unit_function(vec![
            constant(0, 1),
            constant(1, 2),
            Inst::Func {
                dst: ValueId(2),
                ty: Type::Function(vec![Type::I64, Type::I64], Box::new(Type::I64)),
                name: "add".to_string(),
            },
            Inst::CallValue {
                dst: ValueId(3),
                ty: Type::I64,
                callee: ValueId(2),
                args: vec![ValueId(0)],
                offset: 0,
                line: 0,
            },
        ]);
        module.functions.push(add_function());
        assert_eq!(
            refusal(&module),
            (
                CALL,
                "function `one`, block 0 (1 arguments and 2 parameters): a call or a spawn names a function the module declares and passes the number of arguments it takes".to_string()
            )
        );
    }

    #[test]
    fn a_call_through_a_value_with_an_argument_of_the_wrong_type_is_refused() {
        let mut module = unit_function(vec![
            constant(0, 1),
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Bool(true),
            },
            Inst::Func {
                dst: ValueId(2),
                ty: Type::Function(vec![Type::I64, Type::I64], Box::new(Type::I64)),
                name: "add".to_string(),
            },
            Inst::CallValue {
                dst: ValueId(3),
                ty: Type::I64,
                callee: ValueId(2),
                args: vec![ValueId(0), ValueId(1)],
                offset: 0,
                line: 0,
            },
        ]);
        module.functions.push(add_function());
        assert_eq!(
            refusal(&module),
            (
                ARGUMENT_TYPE,
                "function `one`, block 0 (`%1` is a Bool): a call passes an argument of the type the parameter has".to_string()
            )
        );
    }

    #[test]
    fn a_closure_whose_captures_are_not_the_lifted_parameters_is_refused() {
        // `fn add(a: Int64, b: Int64) -> Int64` as a closure of `(Int64) -> Int64` capturing a
        // `Bool`: the lifted function would take a `Bool` first, and it takes an `Int64`.
        let mut module = unit_function(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Bool(true),
            },
            Inst::Closure {
                dst: ValueId(1),
                ty: Type::Function(vec![Type::I64], Box::new(Type::I64)),
                name: "add".to_string(),
                captures: vec![ValueId(0)],
            },
        ]);
        module.functions.push(add_function());
        assert_eq!(
            refusal(&module),
            (
                OPERAND_TYPE,
                "function `one`, block 0 (`add`, whose signature is (Int64, Int64) -> Int64): a value an instruction takes has the type the instruction takes, and a branch tests a Bool".to_string()
            )
        );
    }

    #[test]
    fn a_closure_with_its_captures_and_its_own_parameters_is_valid() {
        // A lifted `add` that captured nothing and takes two `Int64`s, called through its value.
        let mut module = unit_function(vec![
            constant(0, 1),
            constant(1, 2),
            Inst::Closure {
                dst: ValueId(2),
                ty: Type::Function(vec![Type::I64, Type::I64], Box::new(Type::I64)),
                name: "add".to_string(),
                captures: Vec::new(),
            },
            Inst::CallValue {
                dst: ValueId(3),
                ty: Type::I64,
                callee: ValueId(2),
                args: vec![ValueId(0), ValueId(1)],
                offset: 0,
                line: 0,
            },
            Inst::Print {
                values: vec![ValueId(3)],
            },
        ]);
        module.functions.push(add_function());
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn a_function_value_passed_and_called_is_valid() {
        let mut module = unit_function(vec![
            constant(0, 1),
            constant(1, 2),
            Inst::Func {
                dst: ValueId(2),
                ty: Type::Function(vec![Type::I64, Type::I64], Box::new(Type::I64)),
                name: "add".to_string(),
            },
            Inst::CallValue {
                dst: ValueId(3),
                ty: Type::I64,
                callee: ValueId(2),
                args: vec![ValueId(0), ValueId(1)],
                offset: 0,
                line: 0,
            },
            Inst::Print {
                values: vec![ValueId(3)],
            },
        ]);
        module.functions.push(add_function());
        assert_eq!(validate(&module), Ok(()));
    }

    #[test]
    fn two_functions_with_one_name_are_refused() {
        let mut broken = module();
        let copy = broken.functions[1].clone();
        broken.functions.push(copy);
        assert_eq!(validate(&broken).unwrap_err().rule, NAME);
    }

    /// Every instruction kind, named here, so a new one cannot be added without a decision.
    ///
    /// This asserts little about the instructions themselves on purpose: its value is that it stops
    /// compiling when a variant is added to [`Inst`], which is the moment to ask the questions
    /// `docs/instructions.md` lists — what it defines, what it uses, whether it names a function,
    /// whether it ends a block, whether it can go when nothing reads it, and what each pass does
    /// with a kind it does not know. The arm is written for the whole enum and there is no `_ =>`,
    /// because a catch-all would make the list stop being a list.
    /// The name of an instruction kind, one arm per variant with no catch-all: a new variant does
    /// not compile until its arm is written here.

    #[test]
    fn every_instruction_kind_is_named_in_the_list_the_passes_are_checked_against() {
        assert_eq!(
            kind(&Inst::Phi {
                dst: ValueId(0),
                ty: Type::Unit,
                incoming: Vec::new()
            }),
            "phi"
        );
        assert_eq!(
            kind(&Inst::Spawn {
                dst: ValueId(0),
                function: "work".to_string(),
                offset: 0,
                line: 0
            }),
            "spawn"
        );
        // The two that name a function are the two this list is here for: a pass that keeps a
        // function alive asks `names_a_function`, and an instruction missing from that answer is a
        // function that goes missing from the module.
        assert_eq!(
            Inst::Spawn {
                dst: ValueId(0),
                function: "work".to_string(),
                offset: 0,
                line: 0
            }
            .names_a_function(),
            Some("work")
        );
    }
}

#[cfg(test)]
pub(crate) mod emission_coverage {
    //! Every instruction kind reaches the back end, and every line it writes parses through the
    //! compiler's own encoder.
    //!
    //! The first check says the programs below reach all of `Inst`'s kinds; the second says the
    //! lines those programs make the emitter write are lines the encoder can encode. `xor $1, %rax`
    //! was written by `Inst::Not`, refused by the encoder, and green in `tests/yma-lengths.txt`,
    //! because that file is the *corpus's* line set and no corpus program reaches a 64-bit `Not`.
    use std::collections::BTreeSet;

    /// Every kind `kind` can answer. Held to what the programs reach in both directions: a kind no
    /// program reaches fails by name, and a name here that no program reaches fails the same way.
    /// The list is written by hand, which is the one thing the compiler does not force here; what
    /// the compiler does force is `kind`, whose match has no catch-all arm, so a new variant does
    /// not build until it is named there, and the person who names it is the one who finds this
    /// list short.
    pub(crate) const ALL: [&str; 58] = [
        "const",
        "bin",
        "param",
        "call",
        "spawn",
        "join",
        "print",
        "copy",
        "build",
        "field",
        "list",
        "length",
        "text_length",
        "text_byte",
        "read_bytes",
        "open",
        "read_text",
        "write_text",
        "write_bytes",
        "release",
        "int_text",
        "float_text",
        "float_parse",
        "text_slice",
        "at",
        "subsequence",
        "append",
        "set",
        "func",
        "closure",
        "call_value",
        "set_has",
        "set_values",
        "map",
        "map_get",
        "map_has",
        "map_keys",
        "map_values",
        "range",
        "range_from",
        "range_to",
        "tuple",
        "element",
        "some",
        "none",
        "is_some",
        "unwrap",
        "convert",
        "not",
        "case",
        "is_case",
        "case_field",
        "phi",
        "jump",
        "branch",
        "trap",
        "panic",
        "return",
    ];

    /// Programs that between them reach every kind of instruction.
    const PROGRAMS: &[&str] = &[
        "let a = 1 + 2;\nprint(a);\n",
        "fn twice(x: Int) -> Int {\n    return x * 2;\n}\nprint(twice(3));\n",
        "let b: Bool = true;\nif (!b) {\n    print(1);\n}\nprint(2);\n",
        "var i = 0;\nwhile (i < 3) {\n    print(i);\n    i = i + 1;\n}\n",
        "struct Point { x: Int, y: Int }\nlet p = Point(1, 2);\nprint(p.x);\n",
        "let xs = [1, 2, 3];\nprint(len(xs));\nprint(xs[0]);\n",
        "let xs = [1, 2];\nlet ys = push(xs, 3);\nprint(len(ys));\n",
        "let s = \"hello\";\nprint(text_length(s));\nprint(text_byte(s, 0));\nprint(text_slice(s, 1, 3));\n",
        "let f = create(\"/yev/coverage/bytes.bin\");\nwrite_bytes(f, [0, 127, 255]);\n",
        "print(int_text(5));\nprint(float_text(1.5));\n",
        "let t = (1, 2);\nprint(t.0);\n",
        "let o = some(1);\nprint(1);\n",
        "fn work() {\n    print(1);\n}\nlet t = spawn(work);\njoin(t);\n",
        "let f = float_parse(\"1.5\");\nprint(1);\n",
        "panic(\"boom\");\n",
    ];

    /// The corpus's programs and the snippets above: the corpus reaches most kinds, and a snippet
    /// is added for each kind it does not.
    fn programs() -> Vec<String> {
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
            .expect("the corpus is there")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "yev"))
            .collect();
        paths.sort();
        let mut programs: Vec<String> = paths
            .iter()
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .collect();
        programs.extend(PROGRAMS.iter().map(|program| program.to_string()));
        programs
    }

    /// The instruction lines of one assembly, trimmed, with the directives and labels left out.
    fn collect(program: &str, assembly: &str, lines: &mut Vec<(String, String)>) {
        for line in assembly.lines() {
            let line = line.trim();
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with('.')
                || line.ends_with(':')
            {
                continue;
            }
            lines.push((program.to_string(), line.to_string()));
        }
    }

    /// The kinds these programs reach, and every line the emitter writes for them.
    fn reached() -> (BTreeSet<&'static str>, Vec<(String, String)>) {
        let mut kinds = BTreeSet::new();
        let mut lines = Vec::new();
        for program in programs() {
            let program = program.as_str();
            let source =
                crate::source::Source::new("coverage.yev".to_string(), program.to_string());
            // A case that does not compile is a refusal, not a program: the corpus holds both, and
            // this walks the programs. A kind no program reaches is named by the coverage check, so
            // a program dropped here cannot shrink what this holds without saying so.
            let Ok(compiled) = crate::compile(&source) else {
                continue;
            };
            let Ok(module) = crate::lower::lower(compiled.program(), compiled.source()) else {
                continue;
            };
            for function in &module.functions {
                for block in &function.blocks {
                    for inst in &block.insts {
                        kinds.insert(super::kind(inst));
                    }
                }
            }
            let Ok(assembly) = crate::native::assembly(&module) else {
                continue;
            };
            collect(program, &assembly, &mut lines);
            // The counting paths are emitted only when a build asks for them, and nothing here
            // built with the flag until this line: `incq yev_push_in_place(%rip)` sat in that path
            // writing a mnemonic the encoder does not have, and the check below never saw it
            // because the assembly it read never held it. A flagged path is the emitter's output
            // as much as an unflagged one, so the module is assembled a second time with the
            // counters on and its lines go through the same check. The flag is the thread's, so
            // this does not change what another test's build emits while it runs.
            crate::native::set_count_pushes(true);
            let counted = crate::native::assembly(&module);
            crate::native::set_count_pushes(false);
            if let Ok(assembly) = counted {
                collect(program, &assembly, &mut lines);
            }
        }
        (kinds, lines)
    }

    #[test]
    fn every_kind_of_instruction_is_reached_by_a_program_here() {
        let (reached, _) = reached();
        let missing: Vec<&str> = ALL
            .iter()
            .copied()
            .filter(|name| !reached.contains(name))
            .collect();
        assert!(
            missing.is_empty(),
            "{} kinds of instruction are reached by no program here: {:?}",
            missing.len(),
            missing
        );
    }

    #[test]
    fn every_line_the_emitter_writes_parses_through_the_encoder() {
        let (_, lines) = reached();
        let mut refusals = Vec::new();
        for (program, line) in &lines {
            let converted = crate::dialect::to_yma(line);
            let converted = converted.trim();
            if converted.is_empty() || converted.ends_with(':') || converted.starts_with('.') {
                continue;
            }
            if let Err(diagnostic) = crate::yma::parse(converted) {
                refusals.push(format!(
                    "{converted:?} (written {line:?}) from {program:?}: {}: {}",
                    diagnostic.code, diagnostic.message
                ));
            }
        }
        refusals.sort();
        refusals.dedup();
        assert!(
            refusals.is_empty(),
            "{} lines the emitter writes are refused by the encoder: {:?}",
            refusals.len(),
            refusals.iter().take(10).collect::<Vec<_>>()
        );
    }
}
