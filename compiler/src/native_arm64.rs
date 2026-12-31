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
use crate::yir::Module;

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
    text
}

/// The program's assembly for AArch64 Linux.
pub fn assembly(_module: &Module) -> Result<String, Diagnostic> {
    let mut text = String::new();
    text.push_str(".text\n");
    text.push_str(".globl _start\n");
    text.push_str(&runtime());
    Ok(text)
}
