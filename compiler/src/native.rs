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

/// The slot a value lives in, counted down from the frame pointer.
fn slot(value: ValueId) -> String {
    format!("{}(%rbp)", -8 * (value.0 as i64 + 1))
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
    let slots = types.len().max(function.params.len());
    // The frame is a whole number of 16-byte units, so the stack stays where the target's own
    // convention puts it when a call is made.
    let frame = (slots * 8).div_ceil(16) * 16;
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
                            slot(*value),
                            slot(*phi)
                        ));
                    }
                }
            }
            emit_inst(out, module, function, &types, inst, &done)?;
        }
    }
    out.push_str(&format!(
        "{done}:\n    mov yev_depth(%rip), %rcx\n    sub $1, %rcx\n    mov %rcx, yev_depth(%rip)\n    \
         mov %rbp, %rsp\n    pop %rbp\n    ret\n"
    ));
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
    inst: &Inst,
    done: &str,
) -> Result<(), crate::diagnostic::Diagnostic> {
    let name = label(&function.name);
    match inst {
        Inst::Const { dst, value } => match value {
            Constant::Int(number) => {
                out.push_str(&format!(
                    "    mov ${number}, %rax\n    mov %rax, {}\n",
                    slot(*dst)
                ));
            }
            Constant::Bool(answer) => {
                out.push_str(&format!(
                    "    mov ${}, %rax\n    mov %rax, {}\n",
                    i32::from(*answer),
                    slot(*dst)
                ));
            }
            Constant::Unit => {
                out.push_str(&format!("    movq $0, {}\n", slot(*dst)));
            }
            Constant::Str(_) => {
                // The bytes live in `.rodata` with their length in front of them, and the value is a
                // handle to them: nothing is allocated, and the text a program writes is the same
                // text every run (part 07 §7.3).
                let index = text_index(function, *dst);
                out.push_str(&format!(
                    "    lea {}+8(%rip), %rax\n    mov %rax, {}\n",
                    text_label(&label(&function.name), index),
                    slot(*dst)
                ));
            }
            other => {
                return Err(refuse(
                    &Inst::Const {
                        dst: *dst,
                        value: other.clone(),
                    },
                    function,
                ))
            }
        },
        Inst::Param { dst, index } => {
            out.push_str(&format!(
                "    mov {}(%rbp), %rax\n    mov %rax, {}\n",
                16 + 8 * index,
                slot(*dst)
            ));
        }
        Inst::Copy { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    mov %rax, {}\n",
                slot(*value),
                slot(*dst)
            ));
        }
        // The block that enters wrote the value into the slot already.
        Inst::Phi { .. } => {}
        Inst::Not { dst, value } => {
            out.push_str(&format!(
                "    mov {}, %rax\n    xor $1, %rax\n    mov %rax, {}\n",
                slot(*value),
                slot(*dst)
            ));
        }
        Inst::Bin { dst, op, lhs, rhs } => emit_bin(out, op, *dst, *lhs, *rhs, types),
        Inst::Call {
            dst,
            function: callee,
            args,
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
            for arg in args.iter().rev() {
                out.push_str(&format!("    mov {}, %rax\n    push %rax\n", slot(*arg)));
            }
            out.push_str(&format!("    call {}\n", label(&callee.name)));
            if !args.is_empty() {
                out.push_str(&format!("    add ${}, %rsp\n", 8 * args.len()));
            }
            out.push_str(&format!("    mov %rax, {}\n", slot(*dst)));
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
                            slot(*value)
                        ));
                    }
                    Type::Bool => {
                        out.push_str(&format!(
                            "    mov {}, %rdi\n    call yev_print_bool\n",
                            slot(*value)
                        ));
                    }
                    Type::String => {
                        // The handle points at the bytes, and the eight bytes before them are the
                        // length.
                        out.push_str(&format!(
                            "    mov {}, %rsi\n    mov -8(%rsi), %rdx\n    mov $1, %rdi\n    call yev_write\n",
                            slot(*value)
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
                slot(*cond),
                then_block.0,
                else_block.0
            ));
        }
        Inst::Return { value } => {
            match value {
                Some(value) => out.push_str(&format!("    mov {}, %rax\n", slot(*value))),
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
fn emit_bin(out: &mut String, op: &Op, dst: ValueId, lhs: ValueId, rhs: ValueId, types: &[Type]) {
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
                    slot(lhs),
                    slot(rhs),
                    slot(dst)
                ));
                return;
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
                        slot(rhs),
                        slot(lhs),
                        slot(dst)
                    ));
                } else {
                    // `Int64::MIN % -1` is 0: the quotient would leave the range and the remainder
                    // does not, and the machine traps inside the division itself, so a remainder by
                    // -1 answers 0 without dividing at all (part 07 §7.1).
                    out.push_str(&format!(
                        "    mov {}, %rcx\n    test %rcx, %rcx\n    je yev_fault_division\n    \
                         cmp $-1, %rcx\n    je 2f\n    mov {}, %rax\n    cqto\n    idiv %rcx\n    \
                         mov %rdx, %rax\n    jmp 3f\n2:\n    xor %eax, %eax\n3:\n    mov %rax, {}\n",
                        slot(rhs),
                        slot(lhs),
                        slot(dst)
                    ));
                }
                return;
            }
            Op::Eq | Op::NotEq | Op::Lt | Op::Le => {}
        }
    }
    if matches!(ty, Type::String) {
        // Two texts are equal when their bytes are, and each handle names its own length.
        out.push_str(&format!(
            "    mov {}, %rdi\n    mov {}, %rsi\n    call yev_text_equal\n",
            slot(lhs),
            slot(rhs)
        ));
        if matches!(op, Op::NotEq) {
            out.push_str("    xor $1, %al\n");
        }
        out.push_str(&format!(
            "    movzbq %al, %rax\n    mov %rax, {}\n",
            slot(dst)
        ));
        return;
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
        slot(lhs),
        slot(rhs),
        slot(dst)
    ));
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
    out.push_str("    .bss\nyev_depth:\n    .quad 0\n    .section .rodata\n");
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
        overflow = OVERFLOW.len()
    ));
    out
}
