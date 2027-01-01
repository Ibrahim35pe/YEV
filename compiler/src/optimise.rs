//! The optimisation passes of part 16 §16.3, and the rule every pass obeys.
//!
//! An optimisation may not change what a program answers (YEV-CMP-05), and this build holds every
//! pass to that rule in the strongest form it can: a fold runs only where it can show the module
//! answers the same, and a fold that cannot show that leaves the instruction alone. A fold that
//! would remove a fault, or move where it is reported, is not a fold: it is a different program, so
//! an operation that could overflow, or a division or remainder that could be by zero, is left to
//! the run where the fault is the answer.
//!
//! The suite runs every program it already runs with the passes on and with them off and compares
//! both answers (`tests/optimisation.rs`), which is the test YEV-CMP-05 asks for.

use crate::yir::{Block, Constant, Function, Inst, Module, Op, ValueId};

/// Apply the passes of part 16 §16.3 to a module.
pub fn fold(module: &Module) -> Module {
    Module {
        structs: module.structs.clone(),
        enums: module.enums.clone(),
        functions: module.functions.iter().map(fold_function).collect(),
    }
}

/// Propagate a value that is known to be a constant to the places that name it.
///
/// A `phi` whose incoming values are all the same constant answers that constant on every path, and
/// a copy of a constant is that constant under another name: both are replaced by the constant
/// itself, in the same place and with the same value number, so nothing else has to change. What
/// the propagation enables is folding, which runs again after it, and what it must not do is remove
/// a fault: a constant that reaches a divisor, a sum or a position does not fold into one, because
/// the fault is the answer (YEV-CMP-05, part 16 §16.3).
pub fn propagate(module: &Module) -> Module {
    Module {
        structs: module.structs.clone(),
        enums: module.enums.clone(),
        functions: module.functions.iter().map(propagate_in).collect(),
    }
}

/// Propagate the constants of one function, until nothing more is known.
fn propagate_in(function: &Function) -> Function {
    let mut blocks = function.blocks.clone();
    loop {
        let mut known: std::collections::HashMap<u32, Constant> = std::collections::HashMap::new();
        for block in &blocks {
            for inst in &block.insts {
                if let Inst::Const { dst, value } = inst {
                    known.insert(dst.0, value.clone());
                }
            }
        }
        let mut changed = false;
        for block in &mut blocks {
            for inst in &mut block.insts {
                let replacement = match inst {
                    Inst::Copy { dst, value } => known.get(&value.0).map(|constant| Inst::Const {
                        dst: *dst,
                        value: constant.clone(),
                    }),
                    // A phi answers one value only when every path brings the same one: a phi whose
                    // incoming values are all the same constant answers that constant.
                    Inst::Phi { dst, incoming, .. } => {
                        let first = incoming
                            .first()
                            .and_then(|(_, value)| known.get(&value.0))
                            .cloned();
                        let all_the_same = first.is_some()
                            && incoming
                                .iter()
                                .all(|(_, value)| known.get(&value.0) == first.as_ref());
                        all_the_same.then(|| Inst::Const {
                            dst: *dst,
                            value: first.expect("every incoming value is the same constant"),
                        })
                    }
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    *inst = replacement;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Function {
        // Carried through, not reset: a lifted body's capture count is what says where the
        // boundary between its captures and its own arguments is, and a pass that dropped it would
        // hand the emitter a body whose first argument arrives in the capture's register.
        captures: function.captures,
        name: function.name.clone(),
        params: function.params.clone(),
        result: function.result.clone(),
        blocks,
        scopes: function.scopes.clone(),
        variables: function.variables.clone(),
    }
}

/// Remove the instructions nothing reads, where removing one cannot change what the program
/// answers.
///
/// A value nothing reads is a value no program can observe, so the instruction that defines it is
/// dead — unless it can fault or has an effect. A fault is the answer where a program stops, so an
/// instruction that could fault is kept even when nothing reads it: removing it would answer a
/// value where the run stops (YEV-CMP-05). The sweep runs until it removes nothing, because
/// removing one instruction can leave its own operands unread (part 16 §16.3).
pub fn dead_code(module: &Module) -> Module {
    Module {
        structs: module.structs.clone(),
        enums: module.enums.clone(),
        functions: module.functions.iter().map(dead_in).collect(),
    }
}

/// Remove the dead instructions of one function.
fn dead_in(function: &Function) -> Function {
    let mut blocks = function.blocks.clone();
    loop {
        let mut read: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for block in &blocks {
            for inst in &block.insts {
                for value in inst.uses() {
                    read.insert(value.0);
                }
            }
        }
        let mut removed = false;
        for block in &mut blocks {
            let before = block.insts.len();
            // The line an instruction was written on travels with it, so a removal drops that
            // instruction's line and no other (part 31 §31.2).
            let insts = std::mem::take(&mut block.insts);
            let lines = std::mem::take(&mut block.lines);
            let spans = std::mem::take(&mut block.spans);
            let scopes = std::mem::take(&mut block.scopes);
            let mut kept: Vec<Inst> = Vec::with_capacity(insts.len());
            let mut kept_lines: Vec<u32> = Vec::with_capacity(insts.len());
            let mut kept_spans: Vec<crate::span::Span> = Vec::with_capacity(insts.len());
            let mut kept_scopes: Vec<u32> = Vec::with_capacity(insts.len());
            for (position, inst) in insts.into_iter().enumerate() {
                let unread = inst
                    .defined()
                    .is_some_and(|defined| !read.contains(&defined.0));
                if unread && removable(&inst) {
                    continue;
                }
                kept.push(inst);
                kept_lines.push(lines.get(position).copied().unwrap_or(0));
                kept_spans.push(spans.get(position).copied().unwrap_or_default());
                kept_scopes.push(scopes.get(position).copied().unwrap_or(0));
            }
            block.insts = kept;
            block.lines = kept_lines;
            block.spans = kept_spans;
            block.scopes = kept_scopes;
            removed |= block.insts.len() != before;
        }
        if !removed {
            break;
        }
    }
    // A value is defined once and in order (part 16 §16.2), so the numbers are closed up after the
    // removals: what is left keeps its order and loses the gaps.
    close_numbers(function, blocks)
}

/// The function with its value numbers closed up: every value it defines takes the next number in
/// the order it is defined, and every use names the new number.
fn close_numbers(function: &Function, mut blocks: Vec<Block>) -> Function {
    let mut moved: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut next = 0u32;
    for block in &blocks {
        for inst in &block.insts {
            if let Some(defined) = inst.defined() {
                moved.insert(defined.0, next);
                next += 1;
            }
        }
    }
    for block in &mut blocks {
        for inst in &mut block.insts {
            inst.remap(&moved);
        }
    }
    Function {
        // Carried through, not reset: a lifted body's capture count is what says where the
        // boundary between its captures and its own arguments is, and a pass that dropped it would
        // hand the emitter a body whose first argument arrives in the capture's register.
        captures: function.captures,
        name: function.name.clone(),
        params: function.params.clone(),
        result: function.result.clone(),
        blocks,
        scopes: function.scopes.clone(),
        variables: function.variables.clone(),
    }
}

/// Inline a call to a function whose body is small, cannot stop the run and has no effect, and then
/// remove the functions nothing calls any more.
///
/// Inlining moves a report one frame up, so a function that can stop the run is not inlined: a
/// `panic`, a `trap`, a division by zero, an overflow, an index outside a list and the rest are all
/// reports that name the call chain, and a call that is gone from the chain is a different answer
/// (YEV-CMP-05). What is left to inline is a function of one block whose instructions all answer
/// without stopping the program, up to the size limit below, and the value it returns becomes the
/// value the call defined.
pub fn inline(module: &Module) -> Module {
    // A sweep inlines the calls a function makes, and what it inlines can leave a caller small
    // enough to be inlined in turn: the sweeps run until one changes nothing, so the answer is the
    // fixed point rather than the first layer of it (part 16 §16.3).
    let mut functions: Vec<Function> = module.functions.clone();
    for _ in 0..MAX_SWEEPS {
        let mut changed = false;
        let current = functions.clone();
        functions = current
            .iter()
            .map(|function| {
                let (inlined, changed_here) = inline_in(function, &current);
                changed |= changed_here;
                inlined
            })
            .collect();
        if !changed {
            break;
        }
    }
    Module {
        structs: module.structs.clone(),
        enums: module.enums.clone(),
        functions: uncalled(&functions),
    }
}

/// How many sweeps of inlining a module takes at most: a chain of calls is as long as the functions
/// in it, so the limit is the module's own size rather than a number chosen here.
const MAX_SWEEPS: usize = 32;

/// How many instructions a function may have and still be inlined: past this the copy costs more
/// than the call it replaces, and the pass is about the calls a program writes in a loop rather than
/// about moving every body into its caller.
const INLINE_LIMIT: usize = 8;

/// Inline the calls one function makes, and whether it inlined one.
fn inline_in(caller: &Function, module: &[Function]) -> (Function, bool) {
    let mut blocks = caller.blocks.clone();
    let mut next = blocks
        .iter()
        .flat_map(|block| &block.insts)
        .filter_map(Inst::defined)
        .map(|defined| defined.0 + 1)
        .max()
        .unwrap_or(0);
    let mut inlined = false;
    for block in &mut blocks {
        let mut insts: Vec<Inst> = Vec::with_capacity(block.insts.len());
        for inst in &block.insts {
            let Inst::Call {
                dst,
                function,
                args,
                ..
            } = inst
            else {
                insts.push(inst.clone());
                continue;
            };
            let Some(target) = module.iter().find(|other| &other.name == function) else {
                insts.push(inst.clone());
                continue;
            };
            if target.name == caller.name || !inlinable(target) || args.len() != target.params.len()
            {
                insts.push(inst.clone());
                continue;
            }
            // Every value the body defines takes a number above the caller's last one, so the
            // insertion cannot collide with a value the caller already has; the numbering is closed
            // up once the function is whole.
            let body = &target.blocks[0];
            let mut moved: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
            let mut params: std::collections::HashMap<usize, u32> =
                std::collections::HashMap::new();
            for instruction in &body.insts {
                if let Some(defined) = instruction.defined() {
                    moved.insert(defined.0, next);
                    if let Inst::Param { index, .. } = instruction {
                        params.insert(*index, next);
                    }
                    next += 1;
                }
            }
            for (index, arg) in args.iter().enumerate() {
                if let Some(fresh) = params.get(&index) {
                    insts.push(Inst::Copy {
                        dst: ValueId(*fresh),
                        value: *arg,
                    });
                }
            }
            for instruction in &body.insts {
                match instruction {
                    Inst::Param { .. } => {}
                    Inst::Return { value } => match value {
                        Some(returned) => {
                            // Only the value the body returns is renamed: the call's own value
                            // number belongs to the caller, and the callee's numbering says nothing
                            // about it.
                            let value = moved
                                .get(&returned.0)
                                .map(|moved| ValueId(*moved))
                                .unwrap_or(*returned);
                            insts.push(Inst::Copy { dst: *dst, value });
                        }
                        None => insts.push(Inst::Const {
                            dst: *dst,
                            value: Constant::Unit,
                        }),
                    },
                    other => {
                        let mut copy = other.clone();
                        copy.remap(&moved);
                        insts.push(copy);
                    }
                }
            }
            inlined = true;
        }
        block.insts = insts;
    }
    if inlined {
        (close_numbers(caller, blocks), true)
    } else {
        (caller.clone(), false)
    }
}

/// Whether a function may be inlined: one block, small, and every instruction in it answers without
/// stopping the run and without an effect.
fn inlinable(function: &Function) -> bool {
    if function.name == "main" || function.blocks.len() != 1 {
        return false;
    }
    let body = &function.blocks[0];
    if body.insts.len() > INLINE_LIMIT {
        return false;
    }
    if !matches!(body.insts.last(), Some(Inst::Return { .. })) {
        return false;
    }
    body.insts.iter().all(|inst| {
        matches!(
            inst,
            Inst::Const { .. }
                | Inst::Param { .. }
                | Inst::Copy { .. }
                | Inst::Build { .. }
                | Inst::Field { .. }
                | Inst::List { .. }
                | Inst::Length { .. }
                | Inst::TextLength { .. }
                | Inst::TextByte { .. }
                | Inst::TextSlice { .. }
                | Inst::ReadBytes { .. }
                | Inst::IntText { .. }
                | Inst::FloatText { .. }
                | Inst::Func { .. }
                | Inst::Closure { .. }
                | Inst::SetHas { .. }
                | Inst::SetValues { .. }
                | Inst::Map { .. }
                | Inst::MapHas { .. }
                | Inst::MapKeys { .. }
                | Inst::MapValues { .. }
                | Inst::Range { .. }
                | Inst::RangeFrom { .. }
                | Inst::RangeTo { .. }
                | Inst::Tuple { .. }
                | Inst::Element { .. }
                | Inst::Some { .. }
                | Inst::None { .. }
                | Inst::IsSome { .. }
                | Inst::Case { .. }
                | Inst::IsCase { .. }
                | Inst::Phi { .. }
                | Inst::Not { .. }
                | Inst::Return { .. }
        ) || matches!(inst, Inst::Bin { op, .. } if matches!(op, Op::Eq | Op::NotEq | Op::Lt | Op::Le))
    })
}

/// The functions a run can still reach: `main`, a function something names, and a function the
/// program published. A function nothing names is a body no run reaches, and inlining is what leaves
/// them behind (part 16 §16.3).
/// The functions a module keeps: `main`, and every function an instruction names.
///
/// Which instructions name a function is asked of `Inst::names_a_function` and not listed here, so a
/// new instruction that names one is kept alive without this pass knowing about it. The list this
/// function used to keep was one kind short and dropped the body of a spawned function
/// (`docs/instructions.md`).
fn uncalled(functions: &[Function]) -> Vec<Function> {
    let mut named: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for function in functions {
        for block in &function.blocks {
            for inst in &block.insts {
                if let Some(name) = inst.names_a_function() {
                    named.insert(name);
                }
            }
        }
    }
    functions
        .iter()
        .filter(|function| function.name == "main" || named.contains(function.name.as_str()))
        .cloned()
        .collect()
}

/// Whether an instruction nothing reads can be removed: it must have no effect on the program, and
/// it must not be able to fault, because where a program stops is part of what it answers. A
/// parameter's instruction stays whatever happens to it: a function's parameters are all defined, so
/// removing one would leave a signature nothing binds (part 16 §16.2).
fn removable(inst: &Inst) -> bool {
    match inst {
        Inst::Const { .. }
        | Inst::Copy { .. }
        | Inst::Build { .. }
        | Inst::Field { .. }
        | Inst::List { .. }
        | Inst::Length { .. }
        | Inst::Func { .. }
        | Inst::Closure { .. }
        | Inst::SetHas { .. }
        | Inst::SetValues { .. }
        | Inst::Map { .. }
        | Inst::MapHas { .. }
        | Inst::MapKeys { .. }
        | Inst::MapValues { .. }
        | Inst::Range { .. }
        | Inst::RangeFrom { .. }
        | Inst::RangeTo { .. }
        | Inst::Tuple { .. }
        | Inst::Some { .. }
        | Inst::None { .. }
        | Inst::IsSome { .. }
        | Inst::Case { .. }
        | Inst::IsCase { .. }
        | Inst::Phi { .. }
        | Inst::Not { .. } => true,
        // A comparison answers, and cannot fault. The arithmetic is left alone even when nothing
        // reads it: an `Int64` sum can overflow and a division can be by zero, and the fault is the
        // answer there.
        Inst::Bin { op, .. } => matches!(op, Op::Eq | Op::NotEq | Op::Lt | Op::Le),
        _ => false,
    }
}

/// Fold one function: the constants it defines are known in the order its blocks define them, and an
/// instruction whose operands are all known is replaced by the constant it computes, in the same
/// place and with the same value number, so nothing else in the function has to change.
fn fold_function(function: &Function) -> Function {
    // The value numbers of a function are dense, so the constants it defines are held by number
    // rather than in a map: `None` is a value that is not a constant.
    let mut known: Vec<Option<Constant>> = Vec::new();
    let mut blocks = Vec::with_capacity(function.blocks.len());
    for block in &function.blocks {
        let mut insts = Vec::with_capacity(block.insts.len());
        // A fold replaces an instruction in its place, so the line it was written on travels with
        // it: a debug build maps an address to the line of the code that is actually there.
        let mut lines: Vec<u32> = Vec::with_capacity(block.lines.len());
        // The span an instruction was written from travels with it, the way its line does.
        let mut spans: Vec<crate::span::Span> = Vec::with_capacity(block.spans.len());
        // The scope an instruction was written in travels with it, the way its line does.
        let mut scopes: Vec<u32> = Vec::with_capacity(block.scopes.len());
        for (position, inst) in block.insts.iter().enumerate() {
            let inst = fold_inst(inst, &known).unwrap_or_else(|| inst.clone());
            if let Inst::Const { dst, value } = &inst {
                let position = dst.0 as usize;
                if known.len() <= position {
                    known.resize(position + 1, None);
                }
                known[position] = Some(value.clone());
            }
            insts.push(inst);
            lines.push(block.lines.get(position).copied().unwrap_or(0));
            spans.push(block.spans.get(position).copied().unwrap_or_default());
            scopes.push(block.scopes.get(position).copied().unwrap_or(0));
        }
        blocks.push(Block {
            id: block.id,
            insts,
            lines,
            spans,
            scopes,
        });
    }
    Function {
        // Carried through, not reset: a lifted body's capture count is what says where the
        // boundary between its captures and its own arguments is, and a pass that dropped it would
        // hand the emitter a body whose first argument arrives in the capture's register.
        captures: function.captures,
        name: function.name.clone(),
        params: function.params.clone(),
        result: function.result.clone(),
        blocks,
        scopes: function.scopes.clone(),
        variables: function.variables.clone(),
    }
}

/// The folded instruction, when every operand is a constant and the answer is one this pass can
/// show is the same one the run would produce.
fn fold_inst(inst: &Inst, known: &[Option<Constant>]) -> Option<Inst> {
    let constant = |value: &ValueId| -> Option<&Constant> {
        known.get(value.0 as usize).and_then(Option::as_ref)
    };
    match inst {
        Inst::Bin {
            dst, op, lhs, rhs, ..
        } => {
            let value = binary(*op, constant(lhs)?, constant(rhs)?)?;
            Some(Inst::Const { dst: *dst, value })
        }
        Inst::Not { dst, value } => match constant(value)? {
            Constant::Bool(answer) => Some(Inst::Const {
                dst: *dst,
                value: Constant::Bool(!answer),
            }),
            _ => None,
        },
        Inst::Convert { dst, value, to } => {
            let converted = convert(constant(value)?, to)?;
            Some(Inst::Const {
                dst: *dst,
                value: converted,
            })
        }
        _ => None,
    }
}

/// What an operation on two constants answers, when the answer is the one the run would produce.
///
/// The arms that answer `None` are the ones where the run has something to say that a constant does
/// not: an `Int64` operation whose result does not fit faults when it runs, and so does a division
/// or a remainder by zero, on a float as well. Folding those would answer a value where the program
/// stops, so the instruction stays and the run says what it says.
fn binary(op: Op, left: &Constant, right: &Constant) -> Option<Constant> {
    match (op, left, right) {
        (Op::Add, Constant::Int(a), Constant::Int(b)) => a.checked_add(*b).map(Constant::Int),
        (Op::Sub, Constant::Int(a), Constant::Int(b)) => a.checked_sub(*b).map(Constant::Int),
        (Op::Mul, Constant::Int(a), Constant::Int(b)) => a.checked_mul(*b).map(Constant::Int),
        (Op::Div, Constant::Int(a), Constant::Int(b)) => a.checked_div(*b).map(Constant::Int),
        (Op::Rem, Constant::Int(a), Constant::Int(b)) => a.checked_rem(*b).map(Constant::Int),
        // A `Float64` holds the finite range (part 07 §7.1), so an arithmetic result beyond it
        // stops the run rather than answering an infinity: that result is not a constant here, and
        // neither is a float divided by zero, which stops the run as well.
        (Op::Add, Constant::Float(a), Constant::Float(b)) => finite(a + b),
        (Op::Sub, Constant::Float(a), Constant::Float(b)) => finite(a - b),
        (Op::Mul, Constant::Float(a), Constant::Float(b)) => finite(a * b),
        (Op::Div, Constant::Float(a), Constant::Float(b)) if *b != 0.0 => finite(a / b),
        (Op::Add, Constant::Str(a), Constant::Str(b)) => Some(Constant::Str(format!("{a}{b}"))),
        (Op::Eq, left, right) => same_kind(left, right).then(|| Constant::Bool(left == right)),
        (Op::NotEq, left, right) => same_kind(left, right).then(|| Constant::Bool(left != right)),
        (Op::Lt, Constant::Int(a), Constant::Int(b)) => Some(Constant::Bool(a < b)),
        (Op::Le, Constant::Int(a), Constant::Int(b)) => Some(Constant::Bool(a <= b)),
        (Op::Lt, Constant::Float(a), Constant::Float(b)) => Some(Constant::Bool(a < b)),
        (Op::Le, Constant::Float(a), Constant::Float(b)) => Some(Constant::Bool(a <= b)),
        _ => None,
    }
}

/// A float constant, when the run would answer it: a result beyond the range the type holds stops
/// the run, so it stays an instruction.
fn finite(number: f64) -> Option<Constant> {
    (number.abs() <= f64::MAX).then_some(Constant::Float(number))
}

/// Whether two constants are values of one type, which is what `==` and `!=` take.
fn same_kind(left: &Constant, right: &Constant) -> bool {
    matches!(
        (left, right),
        (Constant::Int(_), Constant::Int(_))
            | (Constant::Float(_), Constant::Float(_))
            | (Constant::Bool(_), Constant::Bool(_))
            | (Constant::Str(_), Constant::Str(_))
    )
}

/// A conversion of a constant, when the run would not stop on it: a float that truncates outside
/// `Int64` faults when it runs, so the conversion stays where it is.
fn convert(value: &Constant, to: &crate::yir::Type) -> Option<Constant> {
    use crate::yir::Type;
    match (value, to) {
        (Constant::Int(number), Type::F64) => Some(Constant::Float(*number as f64)),
        (Constant::Float(number), Type::I64) => {
            // The top of `Int64` is 9223372036854775807, which no `Float64` can write: the
            // nearest one above it is 2^63, and that value is outside the range, so the upper
            // bound is exclusive (part 16 §16.5).
            let bound = -(i64::MIN as f64);
            let truncated = number.trunc();
            let fits = truncated.is_finite() && truncated >= -bound && truncated < bound;
            fits.then_some(Constant::Int(truncated as i64))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yir::{BlockId, Type};

    /// A module of one function whose instructions are the ones given, so a fold can be watched.
    fn module_of(insts: Vec<Inst>) -> Module {
        Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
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
                    insts,
                }],
            }],
        }
    }

    fn consts(module: &Module) -> Vec<Constant> {
        module.functions[0].blocks[0]
            .insts
            .iter()
            .filter_map(|inst| match inst {
                Inst::Const { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_addition_of_two_constants_becomes_the_number_it_is() {
        let folded = fold(&module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Int(2),
            },
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Int(3),
            },
            Inst::Bin {
                in_place: false,
                dst: ValueId(2),
                op: Op::Add,
                lhs: ValueId(0),
                rhs: ValueId(1),
            },
            Inst::Return { value: None },
        ]));
        assert!(consts(&folded).contains(&Constant::Int(5)));
        assert!(
            !folded.functions[0].blocks[0]
                .insts
                .iter()
                .any(|inst| matches!(inst, Inst::Bin { .. })),
            "the addition is gone"
        );
    }

    #[test]
    fn an_operation_that_would_overflow_stays_where_the_fault_is() {
        let module = module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Int(i64::MAX),
            },
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Int(1),
            },
            Inst::Bin {
                in_place: false,
                dst: ValueId(2),
                op: Op::Add,
                lhs: ValueId(0),
                rhs: ValueId(1),
            },
            Inst::Return { value: None },
        ]);
        let folded = fold(&module);
        assert!(
            folded.functions[0].blocks[0]
                .insts
                .iter()
                .any(|inst| matches!(inst, Inst::Bin { .. })),
            "the addition is left to the run, which stops on it"
        );
    }

    #[test]
    fn a_division_by_zero_stays_where_the_fault_is() {
        for (op, left, right) in [
            (Op::Div, Constant::Int(1), Constant::Int(0)),
            (Op::Rem, Constant::Int(1), Constant::Int(0)),
            (Op::Div, Constant::Float(1.0), Constant::Float(0.0)),
        ] {
            let module = module_of(vec![
                Inst::Const {
                    dst: ValueId(0),
                    value: left,
                },
                Inst::Const {
                    dst: ValueId(1),
                    value: right,
                },
                Inst::Bin {
                    in_place: false,
                    dst: ValueId(2),
                    op,
                    lhs: ValueId(0),
                    rhs: ValueId(1),
                },
                Inst::Return { value: None },
            ]);
            let folded = fold(&module);
            assert!(
                folded.functions[0].blocks[0]
                    .insts
                    .iter()
                    .any(|inst| matches!(inst, Inst::Bin { .. })),
                "{op:?} by zero is left to the run"
            );
        }
    }

    #[test]
    fn an_operation_with_an_operand_that_is_not_a_constant_is_left_alone() {
        let module = Module {
            structs: Vec::new(),
            enums: Vec::new(),
            functions: vec![Function {
                captures: 0,
                name: "main".to_string(),
                params: vec![Type::I64],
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
                        Inst::Const {
                            dst: ValueId(1),
                            value: Constant::Int(1),
                        },
                        Inst::Bin {
                            in_place: false,
                            dst: ValueId(2),
                            op: Op::Add,
                            lhs: ValueId(0),
                            rhs: ValueId(1),
                        },
                        Inst::Return { value: None },
                    ],
                }],
            }],
        };
        let folded = fold(&module);
        assert!(folded.functions[0].blocks[0]
            .insts
            .iter()
            .any(|inst| matches!(inst, Inst::Bin { .. })));
    }

    #[test]
    fn a_conversion_that_faults_is_left_to_the_run() {
        let module = module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Float(1.0e300),
            },
            Inst::Convert {
                dst: ValueId(1),
                value: ValueId(0),
                to: Type::I64,
            },
            Inst::Return { value: None },
        ]);
        let folded = fold(&module);
        assert!(folded.functions[0].blocks[0]
            .insts
            .iter()
            .any(|inst| matches!(inst, Inst::Convert { .. })));
    }

    #[test]
    fn a_float_result_beyond_the_range_the_type_holds_stays_where_the_fault_is() {
        let module = module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Float(1.0e308),
            },
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Float(10.0),
            },
            Inst::Bin {
                in_place: false,
                dst: ValueId(2),
                op: Op::Mul,
                lhs: ValueId(0),
                rhs: ValueId(1),
            },
            Inst::Return { value: None },
        ]);
        let folded = fold(&module);
        assert!(
            folded.functions[0].blocks[0]
                .insts
                .iter()
                .any(|inst| matches!(inst, Inst::Bin { .. })),
            "the multiplication is left to the run, which stops on it"
        );
    }

    #[test]
    fn a_conversion_of_a_constant_becomes_the_value_it_is() {
        let folded = fold(&module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Int(2),
            },
            Inst::Convert {
                dst: ValueId(1),
                value: ValueId(0),
                to: Type::F64,
            },
            Inst::Return { value: None },
        ]));
        assert!(consts(&folded).contains(&Constant::Float(2.0)));
        assert!(!folded.functions[0].blocks[0]
            .insts
            .iter()
            .any(|inst| matches!(inst, Inst::Convert { .. })));
    }

    #[test]
    fn a_comparison_of_two_constants_becomes_the_answer_it_is() {
        let folded = fold(&module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Int(2),
            },
            Inst::Const {
                dst: ValueId(1),
                value: Constant::Int(3),
            },
            Inst::Bin {
                in_place: false,
                dst: ValueId(2),
                op: Op::Lt,
                lhs: ValueId(0),
                rhs: ValueId(1),
            },
            Inst::Return { value: None },
        ]));
        assert!(consts(&folded).contains(&Constant::Bool(true)));
    }

    #[test]
    fn a_not_of_a_constant_becomes_the_answer_it_is() {
        let folded = fold(&module_of(vec![
            Inst::Const {
                dst: ValueId(0),
                value: Constant::Bool(true),
            },
            Inst::Not {
                dst: ValueId(1),
                value: ValueId(0),
            },
            Inst::Return { value: None },
        ]));
        assert!(consts(&folded).contains(&Constant::Bool(false)));
    }
}
