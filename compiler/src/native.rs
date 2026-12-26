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

/// The target this back end emits for, as part 31 §31.2 and §31.7 name it: the architecture, the
/// system and the ABI, because an architecture alone does not say how a call is made.
pub const TARGET: &str = "x86_64-unknown-linux-gnu";

/// The code a program is refused with when this back end cannot emit it yet.
pub use crate::lower::NOT_COMPILED;

/// What a run says when it divides by zero, in the interpreter's words and under its code.
pub const DIVISION: &str = "error[YEV4016]: division by zero\n";

/// What a run says when an `Int64` leaves its range, in the interpreter's words and under its code.
pub const OVERFLOW: &str =
    "error[YEV4078]: a run computes an integer outside the range Int64 has\n";

/// What a run says when it reaches the end of the arena this back end gives it. The interpreter has no
/// such limit, because it allocates from the host, so this is a stated property of this back end, the
/// way the interpreter's statement ceiling is a property of the interpreter (part 16 §16.5).
pub const MEMORY: &str =
    "error[YEV5029]: this run reached the end of the memory this back end gives it\n";

/// The bytes the arena holds, which is the memory a compiled program has (part 16 §16.5).
pub const ARENA: usize = 8 * 1024 * 1024;

/// How a key of a map or a value of a set is compared: the kind the runtime's equality routine is
/// given, or nothing when this stage has no equality for the type. A key is compared by what it
/// holds, so two texts with the same bytes are one key even when they are two handles (part 10 §10.3).
fn key_kind(ty: &Type) -> Option<usize> {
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
fn panic_head(assertion: bool) -> String {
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
const FRAMES: usize = crate::interp::MAX_CALL_DEPTH + 2;

/// What a run says when it asks for a range a list does not have. It is the interpreter's sentence,
/// with the numbers this run actually had (part 16 §16.5).
pub const SUBSEQUENCE_HEAD: &str = "error[YEV4032]: `subsequence` copies a range inside 0 to ";
pub const SUBSEQUENCE_MIDDLE: &str = ", and this call asked for ";
pub const SUBSEQUENCE_BETWEEN: &str = " to ";
pub const SUBSEQUENCE_TAIL: &str = "\n";

/// What a run says when it reads a position a list does not have. It is the interpreter's sentence,
/// with the numbers this run actually had, so a stop on either path reads the same (part 16 §16.5).
pub const AT_HEAD: &str = "error[YEV4026]: this list has ";
pub const AT_MIDDLE: &str = " values, and this reads position ";
pub const AT_TAIL: &str = "\n";

/// The assembly for a module, or the refusal naming the first construct this stage cannot emit.
pub fn assembly(module: &Module) -> Result<String, crate::diagnostic::Diagnostic> {
    for function in &module.functions {
        if let Some(reason) = unending(module, function) {
            return Err(crate::diagnostic::Diagnostic::new(
                crate::diagnostic::Phase::Lower,
                NOT_COMPILED,
                format!(
                    "a loop that cannot leave on its condition is not compiled to machine code yet: \
                     the interpreter stops a run at its ceiling with YEV4042 and this back end does \
                     not count statements, so `{}` is refused rather than left to run where the \
                     interpreter would stop ({reason})",
                    function.name
                ),
                crate::span::Span { start: 0, end: 0 },
            ));
        }
    }
    let mut out = String::new();
    out.push_str("    .text\n");
    for function in &module.functions {
        emit_function(&mut out, module, function)?;
    }
    // The name a frame of a report prints, once per function: the program's name, not the label the
    // machine calls it by, so a report reads what the interpreter's reads (part 12 §12.8).
    out.push_str("    .section .rodata\n");
    for function in &module.functions {
        out.push_str(&format!(
            "yev_function_name_{}:\n    .ascii {:?}\n",
            label(&function.name),
            crate::link::written_name(&function.name)
        ));
    }
    out.push_str("    .text\n");
    out.push_str(&runtime(module));
    Ok(out)
}

/// The label a function is emitted under: the program's names are not the machine's, and a
/// function called `write` would otherwise be the runtime's.
fn label(name: &str) -> String {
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
fn trap_reasons(function: &Function) -> Vec<String> {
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
fn trap_index(function: &Function, reason: &str) -> usize {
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
fn trap_message(function: &Function, reason: &str) -> String {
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
}

impl Layout {
    fn of(module: &Module, types: &[Type]) -> Layout {
        let mut offsets = Vec::with_capacity(types.len());
        let mut used = 0usize;
        for ty in types {
            used += slots_of(module, ty);
            offsets.push(-(used as i64) * 8);
        }
        // The frame is a whole number of 16-byte units, so the stack stays where the target's own
        // convention puts it when a call is made.
        let frame = (used * 8).div_ceil(16) * 16;
        Layout { offsets, frame }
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
fn slots_of(module: &Module, ty: &Type) -> usize {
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
        _ => 1,
    }
}

/// The type of every value a function defines, in the order the instructions define them.
fn types_of(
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
                        .map(|(_, ty)| ty.clone())
                        .unwrap_or(Type::Unit);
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
                    let element = elements.get(*index).cloned().unwrap_or(Type::Unit);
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
                        .cloned()
                        .unwrap_or(Type::Unit);
                    set(*dst, field, &mut types);
                }
                Inst::Phi { dst, ty, .. } => set(*dst, ty.clone(), &mut types),
                Inst::Call { dst, function, .. } => {
                    let callee = module
                        .functions
                        .iter()
                        .find(|other| &other.name == function)
                        .expect("validated: a call names a function the module declares");
                    set(*dst, callee.result.clone(), &mut types)
                }
                // An instruction that defines nothing says nothing about a value's type, and the
                // ones this stage cannot emit are refused where they are emitted.
                Inst::Print { .. }
                | Inst::Jump { .. }
                | Inst::Branch { .. }
                | Inst::Return { .. }
                | Inst::Trap { .. }
                | Inst::Panic { .. } => {}
                other => return Err(refuse(other, function)),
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
        Inst::Print { .. } => "`print` in a native build".to_string(),
        Inst::Copy { .. } => "a copy in a native build".to_string(),
        Inst::Build { .. } => "a struct built in a native build".to_string(),
        Inst::Field { .. } => "a field read in a native build".to_string(),
        Inst::List { .. } => "a list in a native build".to_string(),
        Inst::Length { .. } => "`len` in a native build".to_string(),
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
) -> Result<(), crate::diagnostic::Diagnostic> {
    let types = types_of(module, function)?;
    let layout = Layout::of(module, &types);
    let frame = layout.frame;
    let name = label(&function.name);
    out.push_str(&format!("    .globl {name}\n{name}:\n"));
    out.push_str("    push %rbp\n    mov %rsp, %rbp\n");
    if frame > 0 {
        out.push_str(&format!("    sub ${frame}, %rsp\n"));
    }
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
    for block in &function.blocks {
        out.push_str(&format!("{}_b{}:\n", name, block.id.0));
        let last = block.insts.len().saturating_sub(1);
        for (position, inst) in block.insts.iter().enumerate() {
            if position == last {
                for successor in successors(inst) {
                    for (from, phi, value) in entering.get(&successor).into_iter().flatten() {
                        if *from != block.id.0 {
                            continue;
                        }
                        out.push_str(&format!(
                            "    mov {}, %rax\n    mov %rax, {}\n",
                            layout.slot(*value),
                            layout.slot(*phi)
                        ));
                    }
                }
            }
            emit_inst(out, module, function, &types, &layout, inst, &done)?;
        }
    }
    out.push_str(&format!(
        "{done}:\n    mov yev_depth(%rip), %rcx\n    sub $1, %rcx\n    mov %rcx, yev_depth(%rip)\n    \
         mov %rbp, %rsp\n    pop %rbp\n    ret\n"
    ));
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
    let name = label(&function.name);
    match inst {
        Inst::Const { dst, value } => match value {
            Constant::Int(number) => {
                out.push_str(&format!(
                    "    mov ${number}, %rax\n    mov %rax, {}\n",
                    layout.slot(*dst)
                ));
            }
            Constant::Bool(answer) => {
                out.push_str(&format!(
                    "    mov ${}, %rax\n    mov %rax, {}\n",
                    i32::from(*answer),
                    layout.slot(*dst)
                ));
            }
            Constant::Unit => {
                out.push_str(&format!("    movq $0, {}\n", layout.slot(*dst)));
            }
            Constant::Float(number) => {
                // A `Float64` is the bits of the double in one slot: the machine's own value, so the
                // constant is the number the interpreter holds rather than a decimal that reads as
                // it (part 07 §7.1).
                out.push_str(&format!(
                    "    movabs ${}, %rax\n    mov %rax, {}\n",
                    number.to_bits(),
                    layout.slot(*dst)
                ));
            }
            Constant::Str(_) => {
                // The bytes live in `.rodata` with their length in front of them, and the value is a
                // handle to them: nothing is allocated, and the text a program writes is the same
                // text every run (part 07 §7.3).
                let index = text_index(function, *dst);
                out.push_str(&format!(
                    "    lea {}+8(%rip), %rax\n    mov %rax, {}\n",
                    text_label(&label(&function.name), index),
                    layout.slot(*dst)
                ));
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
                layout.slot(*value),
                layout.slot(*dst)
            ));
        }
        Inst::Bin { dst, op, lhs, rhs } => emit_bin(out, layout, op, *dst, *lhs, *rhs, types)?,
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
            for arg in args.iter().rev() {
                let size = slots_of(module, &types[arg.0 as usize]);
                for slot in (0..size).rev() {
                    let from = if slot == 0 {
                        layout.slot(*arg)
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
            let result = slots_of(module, &callee.result);
            if result > 1 {
                // A result wider than one slot has no convention yet, so it is refused by name rather
                // than read from a register that holds only its first slot.
                return Err(crate::diagnostic::Diagnostic::new(
                    crate::diagnostic::Phase::Lower,
                    NOT_COMPILED,
                    format!(
                        "a `{}` returned from a function is not compiled to machine code yet: function `{}` is refused rather than emitted as something that runs and is wrong",
                        callee.result.written(),
                        function.name
                    ),
                    crate::span::Span { start: 0, end: 0 },
                ));
            }
            out.push_str(&format!("    mov %rax, {}\n", layout.slot(*dst)));
        }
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
                            layout.slot(*value)
                        ));
                    }
                    Type::Bool => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_bool\n",
                            layout.slot(*value)
                        ));
                    }
                    Type::String => {
                        // The handle points at the bytes, and the eight bytes before them are the
                        // length.
                        out.push_str(&format!(
                            "    mov {}, %rsi\n    mov -8(%rsi), %rdx\n    mov $1, %rdi\n    call yev_write\n",
                            layout.slot(*value)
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
            let bytes = 8 * (1 + size * values.len());
            out.push_str(&format!(
                "    mov ${bytes}, %rdi\n    call yev_alloc\n    mov %rax, {}\n    movq ${}, (%rax)\n",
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
                "    mov {}, %rcx\n    mov (%rcx), %r8\n    mov {}, %r9\n    mov {}, %r10\n    cmp %r10, %r9\n    ja 1f\n    cmp %r8, %r10\n    ja 1f\n    mov %r10, %rax\n    sub %r9, %rax\n    imul ${stride}, %rax\n    lea 8(%rax), %rdi\n    call yev_alloc\n    mov %rax, {}\n    mov %r10, %rcx\n    sub %r9, %rcx\n    mov %rcx, (%rax)\n    mov {}, %rsi\n    mov %r9, %rdi\n    imul ${stride}, %rdi\n    add $8, %rdi\n    mov %rcx, %rdx\n    imul ${stride}, %rdx\n    xor %r11, %r11\n2:\n    cmp %rdx, %r11\n    jae 3f\n    mov (%rsi,%rdi,1), %rbx\n    mov %rbx, 8(%rax,%r11,1)\n    add $8, %rdi\n    add $8, %r11\n    jmp 2b\n3:\n    jmp 4f\n1:\n    mov %r8, %rdi\n    mov %r9, %rsi\n    mov %r10, %rdx\n    call yev_fault_subsequence\n4:\n",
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
                "    mov ${}, %rdi\n    call yev_alloc\n    mov %rax, {}\n    movq $0, (%rax)\n",
                (1 + values.len() * size) * 8,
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
                "    mov {}, %rsi\n    mov (%rsi), %rcx\n    mov %rcx, %rdx\n    imul ${}, %rdx\n    lea 8(%rdx), %rdi\n    call yev_alloc\n    mov %rax, {}\n    mov {}, %rsi\n    mov (%rsi), %rcx\n    mov %rcx, (%rax)\n    xor %rdx, %rdx\n1:\n    cmp %rcx, %rdx\n    jae 2f\n    mov %rdx, %r8\n    imul ${}, %r8\n",
                layout.slot(*set),
                8 * size,
                layout.slot(*dst),
                layout.slot(*set),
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
                "    mov ${}, %rdi\n    call yev_alloc\n    mov %rax, {}\n    movq $0, (%rax)\n",
                (1 + keys.len() * (sk + sv)) * 8,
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
                "    mov {}, %rsi\n    mov (%rsi), %rax\n    imul ${}, %rax\n    lea 8(%rax), %rdi\n    call yev_alloc\n    mov %rax, {}\n    mov {}, %rsi\n    mov (%rsi), %rcx\n    mov %rcx, (%rax)\n    xor %rdx, %rdx\n1:\n    cmp %rcx, %rdx\n    jae 2f\n    mov %rdx, %r8\n    imul ${}, %r8\n    mov %rdx, %r9\n    imul ${}, %r9\n",
                layout.slot(*map),
                8 * size,
                layout.slot(*dst),
                layout.slot(*map),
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
        } => {
            let Type::List(item) = &types[value.0 as usize] else {
                return Err(refuse(
                    &Inst::Append {
                        dst: *dst,
                        value: *value,
                        element: *element,
                    },
                    function,
                ));
            };
            let size = slots_of(module, item);
            let stride = 8 * size;
            // `push` answers a new list rather than writing into the one it was given, because a
            // list is a value: the values are copied into a run one element longer, and the run the
            // operand names is untouched (part 16 §16.5).
            out.push_str(&format!(
                "    mov {}, %rcx\n    mov (%rcx), %rdx\n    mov %rcx, %r9\n    mov %rdx, %r8\n    lea 1(%rdx), %rax\n    imul ${stride}, %rax\n    lea 8(%rax), %rdi\n    call yev_alloc\n    mov %rax, {}\n    lea 1(%r8), %rcx\n    mov %rcx, (%rax)\n",
                layout.slot(*value),
                layout.slot(*dst)
            ));
            out.push_str(&format!(
                "    mov %r8, %rcx\n    imul ${stride}, %rcx\n    xor %rsi, %rsi\n1:\n    cmp %rcx, %rsi\n    jae 2f\n    mov 8(%r9,%rsi), %rdi\n    mov %rdi, 8(%rax,%rsi)\n    add $8, %rsi\n    jmp 1b\n2:\n    mov %r8, %rdx\n    imul ${stride}, %rdx\n    add $8, %rdx\n"
            ));
            for slot in 0..size {
                let from = if slot == 0 {
                    layout.slot(*element)
                } else {
                    layout.field(*element, slot - 1)
                };
                out.push_str(&format!(
                    "    mov {from}, %rdi\n    mov %rdi, {}(%rax,%rdx)\n",
                    8 * slot
                ));
            }
        }
        Inst::Length { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    mov (%rax), %rax\n    mov %rax, {}\n",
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
            match value {
                Some(value) => out.push_str(&format!("    mov {}, %rax\n", layout.slot(*value))),
                None => out.push_str("    xor %eax, %eax\n"),
            }
            out.push_str(&format!("    jmp {done}\n"));
        }
        other => return Err(refuse(other, function)),
    }
    Ok(())
}

/// The loop, if the function has one, that cannot leave: a branch on the constant `true` whose
/// false edge nothing else enters and whose body never returns. A run of such a loop ends only by
/// passing the interpreter's ceiling (part 17 §17.4), which this back end does not reproduce, so it
/// is refused rather than left to run where the interpreter would stop.
fn unending(module: &Module, function: &Function) -> Option<String> {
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

/// An arithmetic operation or a comparison, with the fault it can raise.
fn emit_bin(
    out: &mut String,
    layout: &Layout,
    op: &Op,
    dst: ValueId,
    lhs: ValueId,
    rhs: ValueId,
    types: &[Type],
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
                    layout.slot(lhs),
                    layout.slot(rhs),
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
                        layout.slot(rhs),
                        layout.slot(lhs),
                        layout.slot(dst)
                    ));
                } else {
                    // `Int64::MIN % -1` is 0: the quotient would leave the range and the remainder
                    // does not, and the machine traps inside the division itself, so a remainder by
                    // -1 answers 0 without dividing at all (part 07 §7.1).
                    out.push_str(&format!(
                        "    mov {}, %rcx\n    test %rcx, %rcx\n    je yev_fault_division\n    \
                         cmp $-1, %rcx\n    je 2f\n    mov {}, %rax\n    cqto\n    idiv %rcx\n    \
                         mov %rdx, %rax\n    jmp 3f\n2:\n    xor %eax, %eax\n3:\n    mov %rax, {}\n",
                        layout.slot(rhs),
                        layout.slot(lhs),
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
                        layout.slot(rhs)
                    ));
                }
                out.push_str(&format!(
                    "    movsd {lhs}, %xmm0\n    {instruction} {rhs}, %xmm0\n    movq %xmm0, %rax\n    mov %rax, %rcx\n    shl $1, %rcx\n    movabs $0xffe0000000000000, %rdx\n    cmp %rdx, %rcx\n    je 1f\n    jmp 2f\n1:\n    test %rax, %rax\n    js 3f\n    lea yev_float_inf(%rip), %rsi\n    mov ${inf}, %rdx\n    jmp 4f\n3:\n    lea yev_float_neg_inf(%rip), %rsi\n    mov ${neg_inf}, %rdx\n4:\n    call yev_fault_float_range\n2:\n    mov %rax, {dst}\n",
                    lhs = layout.slot(lhs),
                    rhs = layout.slot(rhs),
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
                    layout.slot(lhs),
                    layout.slot(rhs)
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
        // Two texts are equal when their bytes are, and each handle names its own length.
        out.push_str(&format!(
            "    mov {}, %rdi\n    mov {}, %rsi\n    call yev_text_equal\n",
            layout.slot(lhs),
            layout.slot(rhs)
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
        layout.slot(lhs),
        layout.slot(rhs),
        layout.slot(dst)
    ));
    Ok(())
}

/// The runtime every program links: writing to the two streams, and the stops a run can reach.
///
/// The words are the interpreter's, because a program that stops says the same thing whichever path
/// ran it, and the code is the one the interpreter gives that stop.
fn runtime(module: &Module) -> String {
    let mut out = String::from(
        r#"
    .section .rodata
yev_true:
    .ascii "true"
yev_false:
    .ascii "false"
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
                    out.push_str(&format!(
                        "{}:\n    .quad {}\n",
                        text_label(&label(&function.name), index),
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
    out.push_str("    .data\nyev_heap:\n    .quad yev_arena\n");
    out.push_str("    .bss\nyev_arena:\n    .space 8388608\n");
    out.push_str(&format!("yev_frames:\n    .space {}\n", 24 * FRAMES));
    out.push_str("yev_depth:\n    .quad 0\n    .section .rodata\n");
    out.push_str(&format!("yev_memory:\n    .ascii {:?}\n", MEMORY));
    out.push_str(&format!(
        "yev_panic_head:\n    .ascii {:?}\n",
        panic_head(false)
    ));
    out.push_str(&format!(
        "yev_assert_head:\n    .ascii {:?}\n",
        panic_head(true)
    ));
    out.push_str(&format!("yev_float_inf:\n    .ascii {:?}\n", INF));
    out.push_str(&format!("yev_float_neg_inf:\n    .ascii {:?}\n", NEG_INF));
    out.push_str(&format!(
        "yev_float_range_head:\n    .ascii {:?}\n",
        FLOAT_RANGE_HEAD
    ));
    out.push_str(&format!(
        "yev_float_range_tail:\n    .ascii {:?}\n",
        FLOAT_RANGE_TAIL
    ));
    out.push_str(&format!("yev_frame_head:\n    .ascii {:?}\n", FRAME_HEAD));
    out.push_str(&format!(
        "yev_frame_middle:\n    .ascii {:?}\n",
        FRAME_MIDDLE
    ));
    out.push_str(&format!("yev_frame_tail:\n    .ascii {:?}\n", FRAME_TAIL));
    out.push_str("yev_newline:\n    .ascii \"\\n\"\n");
    out.push_str(&format!(
        "yev_subsequence_head:\n    .ascii {:?}\n",
        SUBSEQUENCE_HEAD
    ));
    out.push_str(&format!(
        "yev_subsequence_middle:\n    .ascii {:?}\n",
        SUBSEQUENCE_MIDDLE
    ));
    out.push_str(&format!(
        "yev_subsequence_between:\n    .ascii {:?}\n",
        SUBSEQUENCE_BETWEEN
    ));
    out.push_str(&format!(
        "yev_subsequence_tail:\n    .ascii {:?}\n",
        SUBSEQUENCE_TAIL
    ));
    out.push_str(&format!("yev_at_head:\n    .ascii {:?}\n", AT_HEAD));
    out.push_str(&format!("yev_at_middle:\n    .ascii {:?}\n", AT_MIDDLE));
    out.push_str(&format!("yev_at_tail:\n    .ascii {:?}\n", AT_TAIL));
    out.push_str(&format!("yev_division:\n    .ascii {:?}\n", DIVISION));
    out.push_str(&format!("yev_overflow:\n    .ascii {:?}\n", OVERFLOW));
    out.push_str(&format!(
        r#"
    .text
    .globl _start
_start:
    call yev_main
    mov $60, %rax
    xor %rdi, %rdi
    syscall

# write: %rdi is the stream, %rsi the bytes, %rdx how many.
yev_write:
    mov $1, %rax
    syscall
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
    lea yev_memory(%rip), %rsi
    mov ${memory}, %rdx
    jmp yev_fault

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
    mov $60, %rax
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
    mov $60, %rax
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
    mov $60, %rax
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
    mov $60, %rax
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
yev_fault_overflow:
    lea yev_overflow(%rip), %rsi
    mov ${overflow}, %rdx
    jmp yev_fault
yev_fault:
    mov $2, %rdi
    call yev_write
    mov $60, %rax
    mov $1, %rdi
    syscall
"#,
        division = DIVISION.len(),
        overflow = OVERFLOW.len(),
        arena = ARENA,
        memory = MEMORY.len(),
        float_head = FLOAT_RANGE_HEAD.len(),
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
        at_tail = AT_TAIL.len()
    ));
    out
}
