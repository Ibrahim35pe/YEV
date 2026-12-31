//! The AArch64 emitter.
//!
//! The runtime this writes is a line-for-line mirror of the one in `native.rs`: the same routines,
//! the same labels, the same order, so that the two texts can be compared routine by routine and
//! so that the second runtime doubles as the description of a third written in YEV.
//!
//! It is a sibling of `native.rs` rather than a parameter of it. The two targets do not share an
//! operand model - `push`/`pop` are 23,761 sites on x86-64 and neither instruction exists here, and
//! 22 of the 114 assembly shapes the emitter writes need a scratch register on this target where
//! the x86 form needs none - so a table under one emission sequence would have to express a
//! changed frame model, which a table cannot do.

use crate::diagnostic::Diagnostic;
use crate::yir::{Constant, Function, Inst, Module, ValueId};

/// The routines every program carries, in the order the x86 runtime writes them.
///
/// One routine so far. `_start` is the whole of what a program that only exits needs, and it is
/// where the mirror begins: the x86 `_start` calls `yev_main`, drains the tasks a program never
/// joined, and makes the exit call; this one has nothing to call yet and nothing to drain.
pub fn runtime() -> String {
    let mut text = routines();
    text.push_str("_start:\n");
    // The status is 0 because nothing has produced one yet: `yev_main` does not exist on this
    // target, so there is nothing for a program to have answered. The three instructions are the
    // same three the smoke test writes by hand, which is what makes the two tests agree.
    text.push_str(&format!(
        "    mov x0, #0\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
    text
}

/// The runtime's routines, without `_start`: the two the print path needs, mirroring the x86-64
/// `yev_write` and `yev_print_i64` label for label and instruction for instruction.
///
/// They are a function of their own because a test needs to call them with its own values, and
/// because `_start` is the entry: it comes last, after everything it calls.
pub fn routines() -> String {
    let mut text = String::new();
    // `yev_write`: the write call, with the descriptor, the buffer and the length already in `x0`,
    // `x1` and `x2`. `__NR_write` is 64 in `asm-generic/unistd.h`, which is where `EXIT`'s 93 comes
    // from as well. The x86 routine is the same three instructions with a different number in a
    // different register, and the call returns the count written in `x0`, which nothing here reads.
    text.push_str("yev_write:\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::WRITE));
    text.push_str("    svc #0\n");
    text.push_str("    ret\n");
    // `yev_print_i64`: the value in `x0`, written to the standard output.
    //
    // The x86 routine keeps its digits in a 64-byte frame below `%rbp` and writes them backwards
    // from the end; this one keeps them in a 64-byte frame below `sp` and writes them backwards
    // from its last byte. The frame is 64 bytes because the longest value is 19 digits and a sign
    // is one more, so the buffer cannot be overrun; it is a multiple of 16 so the stack stays
    // aligned for the call the routine makes.
    text.push_str("yev_print_i64:\n");
    text.push_str("    sub sp, sp, #64\n");
    // The link register is saved because the routine calls `yev_write`: a `bl` overwrites `x30`,
    // and the `ret` at the end would go back into the middle of this routine instead of to its
    // caller. The x86 routine's `call` pushes the return address on the stack and its `ret` pops
    // it; here the frame holds it, in the eight bytes below the digits.
    text.push_str("    str x30, [sp]\n");
    text.push_str("    add x9, sp, #63\n");
    text.push_str("    mov x10, x0\n");
    text.push_str("    mov x11, #0\n");
    text.push_str("    cmp x10, #0\n");
    text.push_str("    b.ge 1f\n");
    text.push_str("    mov x11, #1\n");
    text.push_str("    neg x10, x10\n");
    text.push_str("1:\n");
    text.push_str("    mov x12, #10\n");
    text.push_str("2:\n");
    // The quotient and the remainder of one division: `udiv` gives the first, and `msub` the
    // second as `x10 - x13*10`, which is the digit. Dividing a magnitude is why the value was
    // negated above rather than divided as a signed number.
    text.push_str("    udiv x13, x10, x12\n");
    text.push_str("    msub x14, x13, x12, x10\n");
    text.push_str("    add x14, x14, #48\n");
    text.push_str("    strb w14, [x9]\n");
    text.push_str("    sub x9, x9, #1\n");
    text.push_str("    mov x10, x13\n");
    text.push_str("    cbnz x10, 2b\n");
    text.push_str("    cmp x11, #0\n");
    text.push_str("    b.eq 3f\n");
    text.push_str("    mov x15, #45\n");
    text.push_str("    strb w15, [x9]\n");
    text.push_str("    sub x9, x9, #1\n");
    text.push_str("3:\n");
    // The length is the distance from the first digit to the end of the frame, and the buffer is
    // the first digit: one subtraction gives both what `yev_write` wants.
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    add x2, sp, #64\n");
    text.push_str("    sub x2, x2, x9\n");
    text.push_str("    mov x1, x9\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #64\n");
    text.push_str("    ret\n");
    // `yev_print_bool`: the value in `x0`, written as the word it stands for. The x86 routine tests
    // it, picks one of two messages and falls into the write; this one does the same with a
    // conditional branch over the second message, because a branch to a name is a relocation the
    // linker fills and a jump over one is the same thing written shorter.
    text.push_str("yev_print_bool:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.eq 1f\n");
    text.push_str("    adr x1, yev_true\n");
    text.push_str("    mov x2, #4\n");
    text.push_str("    b 2f\n");
    text.push_str("1:\n");
    text.push_str("    adr x1, yev_false\n");
    text.push_str("    mov x2, #5\n");
    text.push_str("2:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    ret\n");
    text
}

/// The runtime's own strings, written last for the same reason a program's are: a string's bytes
/// are not instructions, and four bytes of text between two instructions put the next one off its
/// four-byte boundary.
pub fn runtime_strings() -> String {
    let mut text = String::new();
    text.push_str("yev_true:\n    .ascii \"true\"\n");
    text.push_str("yev_false:\n    .ascii \"false\"\n");
    text
}

/// The program's assembly for AArch64 Linux.
///
/// The runtime first, then the program's own functions, then `_start` - the entry is last because
/// everything it calls has to exist before the linker places it, and because a reader opening the
/// file finds the routines before the code that uses them.
///
/// What the program's functions may hold is a floor, not a shape: a constant, a print of one, and
/// a return. Everything else is refused by name rather than skipped, because a back end that
/// silently leaves an instruction out produces a program that runs and does less than it says.
pub fn assembly(module: &Module) -> Result<String, Diagnostic> {
    let mut text = String::new();
    text.push_str(".text\n");
    text.push_str(&routines());
    let mut strings: Vec<(String, String)> = Vec::new();
    for function in &module.functions {
        text.push_str(&body(function, &mut strings)?);
    }
    text.push_str(".globl _start\n_start:\n");
    // The program's entry, then the exit call. The x86 `_start` drains the tasks a program never
    // joined after this; there are no tasks on this target yet, so there is nothing to drain, and
    // the status is 0 because a program that only prints has not produced one.
    text.push_str(&format!("    bl {}\n", entry(function_name(module))));
    text.push_str(&format!(
        "    mov x0, #0\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
    // The strings last, and in the same section as the code: `adr` reaches a name in its own
    // section with one relocation, and a separate section would need the linker to place two
    // sections within a megabyte of each other for the reach to hold. They come after the code
    // because a string's bytes are not instructions: five bytes of text between two instructions
    // put the next one off its four-byte boundary, and the call that followed it was refused as a
    // branch reaching a name -45 bytes away.
    for (label, text_of_string) in &strings {
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(text_of_string)
        ));
    }
    text.push_str(&runtime_strings());
    Ok(text)
}

/// The label a program's `main` is written as, so `_start` can call it: the same name the x86-64
/// runtime uses, which is what makes the two back ends' entry points one thing to look for.
fn function_name(module: &Module) -> &str {
    module
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .find(|name| *name == "main")
        .unwrap_or("main")
}

/// The label `_start` calls.
fn entry(name: &str) -> String {
    format!("yev_{name}")
}

/// Where a computed value lives: a register, and for a string the label its bytes are at and how
/// many there are.
enum Placed {
    Int(u8),
    Bool(u8),
    Str {
        register: u8,
        label: String,
        length: usize,
    },
}

/// One function's assembly, for the instructions this back end has.
fn body(function: &Function, strings: &mut Vec<(String, String)>) -> Result<String, Diagnostic> {
    let mut text = String::new();
    text.push_str(&format!("{}:\n", entry(&function.name)));
    // A function saves the link register, because it calls: a `bl` overwrites `x30`, and without
    // this the `ret` at the end goes back into the middle of the function instead of to its caller.
    // Sixteen bytes keeps the stack 16-byte aligned for the call.
    text.push_str("    sub sp, sp, #16\n    str x30, [sp]\n");
    // A value lives in a register until it is used, and the registers are handed out in order. The
    // ones used here are the scratch registers, which the routines may overwrite across a call:
    // every value is consumed before a call that could, because a print loads its argument first.
    // The registers a value may live in: the scratch ones the routines do not keep anything in.
    // `x30` is the link register and `x31` is not a name this assembler has, so a function that
    // wants more registers than this is refused rather than reaching for one of those.
    const FIRST_SCRATCH: u8 = 9;
    const LAST_SCRATCH: u8 = 15;
    let mut next = FIRST_SCRATCH;
    let mut placed: std::collections::HashMap<ValueId, Placed> = std::collections::HashMap::new();
    for block in &function.blocks {
        for instruction in &block.insts {
            match instruction {
                Inst::Const { dst, value } => match value {
                    Constant::Int(number) => {
                        if !(0..=0xFFFF).contains(number) {
                            return Err(refusal(format!(
                                "the constant {number} in `{}` does not fit the 16-bit immediate \
                                 this back end writes",
                                function.name
                            )));
                        }
                        if next > LAST_SCRATCH {
                            return Err(refusal(format!(
                                "the function `{}` has more values than this back end has \
                                 registers for: it uses x{} to x{}, and every constant takes one",
                                function.name, FIRST_SCRATCH, LAST_SCRATCH
                            )));
                        }
                        text.push_str(&format!("    mov x{next}, #{number}\n"));
                        placed.insert(*dst, Placed::Int(next));
                        next += 1;
                    }
                    Constant::Str(text_of_string) => {
                        // The bytes are placed after the program's code and the value is the
                        // address of them: `adr` writes the distance from the instruction to the
                        // label, and the linker fills it once both have addresses. The length is
                        // known here, so the call is given the number rather than reading it back.
                        let length = text_of_string.len();
                        if !(0..=0xFFFF).contains(&length) {
                            return Err(refusal(format!(
                                "a string of {length} bytes in `{}` does not fit the immediate a \
                                 length is loaded with",
                                function.name
                            )));
                        }
                        if next > LAST_SCRATCH {
                            return Err(refusal(format!(
                                "the function `{}` has more values than this back end has \
                                 registers for: it uses x{} to x{}, and every constant takes one",
                                function.name, FIRST_SCRATCH, LAST_SCRATCH
                            )));
                        }
                        let label = format!("yev_string_{}", strings.len());
                        strings.push((label.clone(), text_of_string.clone()));
                        text.push_str(&format!("    adr x{next}, {label}\n"));
                        placed.insert(
                            *dst,
                            Placed::Str {
                                register: next,
                                label,
                                length,
                            },
                        );
                        next += 1;
                    }
                    Constant::Bool(value) => {
                        if next > LAST_SCRATCH {
                            return Err(refusal(format!(
                                "the function `{}` has more values than this back end has \
                                 registers for: it uses x{} to x{}, and every constant takes one",
                                function.name, FIRST_SCRATCH, LAST_SCRATCH
                            )));
                        }
                        let bit = u8::from(*value);
                        text.push_str(&format!("    mov x{next}, #{bit}\n"));
                        placed.insert(*dst, Placed::Bool(next));
                        next += 1;
                    }
                    other => {
                        return Err(refusal(format!(
                            "a constant of {other:?} in `{}`, which this back end does not write",
                            function.name
                        )))
                    }
                },
                Inst::Print { values } => {
                    // One value is what this back end prints. Two would be emitted as two calls,
                    // and the first call leaves the register the second value lives in holding
                    // zero - the integer routine's digit loop ends there - so a print of two would
                    // write the first value and a zero. Refusing two is the honest floor: a back
                    // end that accepts two and prints one of them wrong is worse than one that
                    // says it does not have them.
                    if values.len() != 1 {
                        return Err(refusal(format!(
                            "a print of {} values in `{}`, and this back end prints one",
                            values.len(),
                            function.name
                        )));
                    }
                    for value in values {
                        let Some(where_it_is) = placed.get(value) else {
                            return Err(refusal(format!(
                                "a print of a value `{}` never computed",
                                function.name
                            )));
                        };
                        match where_it_is {
                            Placed::Int(register) => {
                                text.push_str(&format!("    mov x0, x{register}\n"));
                                text.push_str("    bl yev_print_i64\n");
                            }
                            Placed::Bool(register) => {
                                text.push_str(&format!("    mov x0, x{register}\n"));
                                text.push_str("    bl yev_print_bool\n");
                            }
                            Placed::Str {
                                label,
                                length,
                                register,
                            } => {
                                // The bytes are the program's own, written straight out: the
                                // handle is the label, the length is the one the writer counted.
                                let _ = register;
                                text.push_str(&format!("    adr x1, {label}\n"));
                                text.push_str(&format!("    mov x2, #{length}\n"));
                                text.push_str("    mov x0, #1\n");
                                text.push_str("    bl yev_write\n");
                            }
                        }
                    }
                }
                Inst::Return { value: None } => {
                    text.push_str("    ldr x30, [sp]\n    add sp, sp, #16\n    ret\n")
                }
                other => {
                    return Err(refusal(format!(
                        "`{other:?}` is not an instruction this back end has yet, in `{}`",
                        function.name
                    )))
                }
            }
        }
    }
    Ok(text)
}

/// The refusal a back end that does not have an instruction gives.
fn refusal(message: String) -> Diagnostic {
    Diagnostic::new(
        crate::diagnostic::Phase::Assemble,
        crate::yma::MALFORMED_LINE,
        message,
        crate::span::Span { start: 0, end: 1 },
    )
}
