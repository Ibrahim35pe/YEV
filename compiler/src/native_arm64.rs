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
    let mut text = String::new();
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

/// The program's assembly for AArch64 Linux.
pub fn assembly(_module: &Module) -> Result<String, Diagnostic> {
    let mut text = String::new();
    text.push_str(".text\n");
    text.push_str(".globl _start\n");
    text.push_str(&runtime());
    Ok(text)
}
