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
use crate::yir::{BlockId, Constant, Function, Inst, Module, Type, ValueId};

/// The routines every program carries, in the order the x86 runtime writes them.
///
/// The target this back end builds for, named the way the matrix in part 25 §25.1 names a platform
/// and the way `--target` takes it.
pub const TARGET: &str = "aarch64-unknown-linux-gnu";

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
/// `yev_alloc`: the count in `x0`, answered in `x0` as a pointer to that many bytes, with the count
/// written into the eight bytes before them.
///
/// The shape is the one a text already has in this language: a pointer whose length sits in the
/// eight bytes before it, which is what the x86-64 runtime allocates and what every reader of a
/// text expects. The region is `.bss` and the bump pointer is a word beside it, so nothing has to be
/// carried in a register across a call, and no instruction here depends on the heap's address being
/// known before the linker places it: `adr` names both, and the first thing that happens is the
/// store through it.
///
/// What it does not do: it never reuses a byte and it does not fail. A program that allocates past
/// the region writes into whatever follows it, which is why the region is one page and why the
/// reader that follows bounds its own count rather than trusting it.
pub fn allocator() -> String {
    let mut text = String::new();
    text.push_str("yev_alloc:\n");
    text.push_str("    adr x9, yev_heap_next\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    cbnz x10, yev_alloc_has_room\n");
    text.push_str("    adr x10, yev_heap\n");
    text.push_str("yev_alloc_has_room:\n");
    // The advance is rounded up to eight, so every pointer this answers is aligned whatever size was
    // asked for: without the rounding a three-byte allocation put the next block eleven bytes on and
    // every pointer after it inherited the misalignment. Measured before the fix: sizes 3, 8 and 8
    // answered 0x403008, 0x403013 and 0x403023.
    text.push_str("    add x12, x0, #7\n");
    text.push_str("    mov x13, #8\n");
    text.push_str("    udiv x12, x12, x13\n");
    text.push_str("    mul x12, x12, x13\n");
    text.push_str("    add x11, x10, #8\n");
    text.push_str("    add x11, x11, x12\n");
    // The bound is checked before the count word is written, in the quantity the next block will
    // start from: a block whose count word is stored and whose end is past the region has already
    // written over `yev_heap_next`, so a check after the store could refuse nothing. The block's
    // bytes are `[x10 + 8, x11)`, so `x11` equal to `yev_heap_end` is the largest that fits.
    text.push_str("    adr x13, yev_heap_end\n");
    text.push_str("    cmp x11, x13\n");
    text.push_str("    b.hi yev_alloc_full\n");
    text.push_str("    str x11, [x9]\n");
    text.push_str("    str x0, [x10]\n");
    text.push_str("    add x0, x10, #8\n");
    text.push_str("    ret\n");
    // Nothing is freed, so a program that allocates enough reaches this: the refusal writes the
    // sentence and stops with a status that is not 0, rather than answering a block past the region
    // that the scratch run happens to make readable. The link register is not saved because this
    // path never returns - it exits.
    text.push_str("yev_alloc_full:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_heap_full\n");
    text.push_str(&format!("    mov x2, #{}\n", HEAP_FULL.len()));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text
}

/// `yev_open`: the path's bytes in `x0`, its length in `x1`, the flags in `x2`; answers the
/// descriptor in `x0`, and stops the run naming the path when the kernel refuses.
///
/// `openat` takes a path that ends in a zero and a text does not carry one, so the bytes are copied
/// into the heap with a zero after them. That copy is why this could not exist before the allocator:
/// the alternative was one fixed buffer, which makes every path in a program the same path. The
/// pointers are advanced rather than indexed, because this assembler's address is a base register
/// and a displacement and nothing else.
///
/// A refusal is not a handle. The kernel answers a failed call with a negative number, and a program
/// that carried that around as a descriptor would fail later and somewhere else, so the run stops
/// here with the interpreter's shape - its own code, which is the interpreter's to name - and a
/// status that is not 0.
pub fn opener() -> String {
    let mut text = String::new();
    text.push_str("yev_open:\n");
    // The link register is saved because this routine calls the allocator, and a `bl` overwrites the
    // register the caller's `ret` would have used: the first version of this did not save it and the
    // program that called it segfaulted.
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp, #32]\n");
    text.push_str("    str x0, [sp, #0]\n");
    text.push_str("    str x1, [sp, #8]\n");
    text.push_str("    str x2, [sp, #16]\n");
    // The room is checked before anything is allocated, not after: the allocator writes the count
    // word at the block it answers, so a block past the region would already have written over the
    // bump pointer by the time a check could refuse it. Every open costs the path plus nine bytes and
    // nothing is freed, so this is reached by many small opens as surely as by one absurd path.
    text.push_str("    adr x9, yev_heap_next\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    cbnz x10, yev_open_have_base\n");
    text.push_str("    adr x10, yev_heap\n");
    text.push_str("yev_open_have_base:\n");
    // The quantity compared is the one the allocator will consume - the count word plus the size
    // rounded up to eight - not the path plus nine: reserving a different number is sound only while
    // every base is eight-aligned, which is an invariant this check would not state.
    text.push_str("    ldr x1, [sp, #8]\n");
    text.push_str("    add x7, x1, #8\n");
    text.push_str("    mov x13, #8\n");
    text.push_str("    udiv x7, x7, x13\n");
    text.push_str("    mul x7, x7, x13\n");
    text.push_str("    add x7, x7, #8\n");
    text.push_str("    add x7, x10, x7\n");
    text.push_str("    adr x8, yev_heap_end\n");
    text.push_str("    cmp x7, x8\n");
    text.push_str("    b.hi yev_open_too_long\n");
    text.push_str("    add x0, x1, #1\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    str x0, [sp, #24]\n");
    text.push_str("    ldr x3, [sp, #0]\n");
    text.push_str("    ldr x4, [sp, #8]\n");
    text.push_str("    mov x5, #0\n");
    text.push_str("yev_open_copy:\n");
    text.push_str("    cmp x5, x4\n");
    text.push_str("    b.hs yev_open_copied\n");
    text.push_str("    ldrb w6, [x3, #0]\n");
    text.push_str("    strb w6, [x0, #0]\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("    add x0, x0, #1\n");
    text.push_str("    add x5, x5, #1\n");
    text.push_str("    b yev_open_copy\n");
    text.push_str("yev_open_copied:\n");
    text.push_str("    mov x6, #0\n");
    text.push_str("    strb w6, [x0, #0]\n");
    // openat(AT_FDCWD, path, flags, mode)
    text.push_str("    ldr x1, [sp, #24]\n");
    text.push_str("    mov x0, #100\n");
    text.push_str("    neg x0, x0\n");
    text.push_str("    ldr x2, [sp, #16]\n");
    text.push_str("    mov x3, #420\n");
    text.push_str("    mov x8, #56\n");
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.pl yev_open_done\n");
    text.push_str("    bl yev_open_failed\n");
    text.push_str("yev_open_done:\n");
    text.push_str("    ldr x30, [sp, #32]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    // The refusal: "cannot open `" then the path then "`: " then the errno number, and a status of
    // 1. No frame of its own: the caller's is live, and the path's buffer and length are in it. The
    // errno is kept in `x9`, which `yev_write` does not touch.
    // The refusal in the interpreter's sentence: "cannot open `x`: <word> (os error N)". The words
    // come from `crate::native::ERRNO_CAUSES`, the table the x86-64 emitter turns into the same
    // stubs, so the two native back ends agree by construction rather than by two copies of a
    // sentence. No frame of its own: the caller's is live, and the path's buffer and length are in
    // it. The errno is kept in `x9`, which `yev_write` does not touch.
    text.push_str("yev_open_failed:\n");
    text.push_str("    str x0, [sp, #40]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_open\n");
    text.push_str("    mov x2, #13\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    ldr x1, [sp, #24]\n");
    text.push_str("    ldr x2, [sp, #8]\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_open_colon\n");
    text.push_str("    mov x2, #3\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #40]\n");
    text.push_str("    neg x0, x0\n");
    text.push_str("    bl yev_write_errno\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    // The path that could not fit names itself too: a program with several opens should not stop
    // without saying which file was too long.
    text.push_str("yev_open_too_long:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_open\n");
    text.push_str("    mov x2, #13\n");
    text.push_str("    bl yev_write\n");
    // `[sp, #0]` is the path the caller passed; `[sp, #24]` is the copy the allocator fills, and on
    // this path nothing has allocated yet. Reading the copy wrote L bytes of uninitialised stack to
    // the standard error, and the test that used a loop passed anyway because the frame still held
    // the previous call's path.
    text.push_str("    mov x0, #2\n");
    text.push_str("    ldr x1, [sp, #0]\n");
    text.push_str("    ldr x2, [sp, #8]\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_open_colon\n");
    text.push_str("    mov x2, #3\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_path_too_long\n");
    text.push_str("    mov x2, #42\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text.push_str("yev_close:\n");
    text.push_str("    mov x8, #57\n");
    text.push_str("    svc #0\n");
    text.push_str("    ret\n");
    text
}

/// `yev_read_text`: the descriptor in `x0`, answered as a text - a pointer to the bytes with the
/// count that was read in the eight bytes before them.
///
/// The buffer is `READ_SCRATCH`, one byte more than a read answers: that extra byte is what tells a
/// file of exactly `READ_LIMIT` bytes from one that goes on past it, so the limit is a limit and not
/// a guess. A file that fills the scratch is refused rather than truncated, and the refusal names the
/// file's size and the limit - a program cannot tell a text of exactly the limit from one cut at that
/// length, so the run stops instead of answering a text that may be shorter than the file. That is
/// the one place this back end refuses a read it could have half-answered.
pub fn reader() -> String {
    let mut text = String::new();
    // The limit is the language's, not the region's: `READ_LIMIT` bytes are read and the one byte
    // after them is what tells a file of exactly the limit from one that goes on past it. The bytes
    // go into a fixed scratch run, and only what was read is allocated, so a second read costs the
    // file's size rather than the whole region.
    text.push_str("yev_read_text:\n");
    text.push_str("    sub sp, sp, #64\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    str x0, [sp, #16]\n");
    text.push_str("yev_read_loop:\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    adr x1, yev_read_scratch\n");
    text.push_str("    ldr x3, [sp, #16]\n");
    text.push_str("    add x1, x1, x3\n");
    // The count is `READ_SCRATCH` less what is already there: the largest immediate a `mov` takes is
    // sixteen bits, so the constant is built from two halves rather than written as one number.
    text.push_str(&format!("    {}\n", mov_wide("x2", READ_SCRATCH)));
    text.push_str("    sub x2, x2, x3\n");
    text.push_str("    mov x8, #63\n");
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.mi yev_read_failed\n");
    text.push_str("    b.eq yev_read_done\n");
    text.push_str("    ldr x3, [sp, #16]\n");
    text.push_str("    add x3, x3, x0\n");
    text.push_str("    str x3, [sp, #16]\n");
    text.push_str(&format!("    {}\n", mov_wide("x4", READ_SCRATCH)));
    text.push_str("    cmp x3, x4\n");
    text.push_str("    b.hs yev_read_too_large\n");
    text.push_str("    b yev_read_loop\n");
    text.push_str("yev_read_done:\n");
    // Only what was read is allocated, with its count word, and the bytes are copied out of the
    // scratch run: the text a program holds is exactly as long as the file it read.
    text.push_str("    ldr x0, [sp, #16]\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    str x0, [sp, #24]\n");
    text.push_str("    ldr x5, [sp, #16]\n");
    text.push_str("    adr x6, yev_read_scratch\n");
    text.push_str("    mov x7, #0\n");
    text.push_str("yev_read_copy:\n");
    text.push_str("    cmp x7, x5\n");
    text.push_str("    b.hs yev_read_copied\n");
    text.push_str("    ldrb w8, [x6, #0]\n");
    text.push_str("    strb w8, [x0, #0]\n");
    text.push_str("    add x6, x6, #1\n");
    text.push_str("    add x0, x0, #1\n");
    text.push_str("    add x7, x7, #1\n");
    text.push_str("    b yev_read_copy\n");
    text.push_str("yev_read_copied:\n");
    text.push_str("    ldr x5, [sp, #16]\n");
    text.push_str("    ldr x0, [sp, #24]\n");
    text.push_str("    sub x4, x0, #8\n");
    text.push_str("    str x5, [x4]\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #64\n");
    text.push_str("    ret\n");
    text.push_str("yev_read_failed:\n");
    text.push_str("    str x0, [sp, #40]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_read\n");
    text.push_str("    mov x2, #13\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #40]\n");
    text.push_str("    neg x0, x0\n");
    text.push_str("    bl yev_write_errno\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    // The stop is YEV5034's, in the sentence the other two back ends print and with this target's
    // limit as its number: the sentence ends with a colon and a space, so the number follows it and
    // a newline closes the line. The length written is the sentence's own, not a second constant
    // that can drift from it.
    text.push_str("yev_read_too_large:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_read_limit_sentence\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::FILE_SIZE.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str(&format!("    {}\n", mov_wide("x0", READ_LIMIT)));
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_line_end\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text
}

/// Each block's phis: the value each one defines, and the incoming value per block that can enter it.
type Phis = std::collections::HashMap<BlockId, Vec<(ValueId, Vec<(BlockId, ValueId)>)>>;

/// The stores a block makes before it leaves for `to`: one per phi in the block it enters, taking the
/// incoming value that belongs to the block leaving. A phi with no entry for this predecessor is a
/// block that cannot enter that way, so there is nothing to store.
fn phi_stores(
    text: &mut String,
    phis: &Phis,
    slots: &std::collections::HashMap<ValueId, usize>,
    from: BlockId,
    to: BlockId,
    offset_of: &impl Fn(usize) -> u64,
) {
    let Some(entries) = phis.get(&to) else {
        return;
    };
    for (dst, incoming) in entries {
        let Some((_, value)) = incoming.iter().find(|(block, _)| *block == from) else {
            continue;
        };
        let (Some(target), Some(source)) = (slots.get(dst), slots.get(value)) else {
            continue;
        };
        text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*source)));
        text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*target)));
    }
}

/// The bytes the emitted text has produced so far: four for an instruction, a string's own length for
/// `.ascii`, eight for `.quad`, the count for `.space`, and nothing for a label. It exists so the
/// first literal can be anchored to an eight-byte boundary - the assembler has no `.align`, so the
/// padding has to be computed, and a computed pad needs the offset rather than a count of lines.
///
/// Which of its branches run today: on every program that emits a literal, the text before that
/// literal holds only `.text`, `.globl`, labels and instructions, so the instruction branch is the
/// only one exercised and the `.ascii`, `.quad`, `.space` and escape branches are waiting. What would
/// reach them is a directive appearing before the strings - a new one added to the emitter, not a
/// multi-word pseudo-instruction, since this assembler refuses those rather than expanding them. It is
/// public so a test can compare this count against the offset the object actually gives the first
/// literal: the two are independent computations of one number, and nothing else checks they agree.
pub fn section_bytes(emitted: &str) -> usize {
    let mut bytes = 0;
    for line in emitted.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.ends_with(':')
            || line.starts_with('.')
                && !line.starts_with(".ascii")
                && !line.starts_with(".quad")
                && !line.starts_with(".space")
        {
            continue;
        }
        if let Some(rest) = line.strip_prefix(".ascii ") {
            let inner = rest.trim().trim_matches('"');
            bytes += crate::yma::unescape_checked(inner).map_or(inner.len(), |text| text.len());
        } else if let Some(rest) = line.strip_prefix(".quad ") {
            bytes += 8 * rest.split(',').count();
        } else if let Some(rest) = line.strip_prefix(".space ") {
            bytes += rest.trim().parse::<usize>().unwrap_or(0);
        } else {
            bytes += 4;
        }
    }
    bytes
}

/// `direction sp, sp, #chunk` as many times as the frame needs, in chunks of 4080.
///
/// Two rules meet here. `ADD`/`SUB` immediate is taken only when the immediate is twelve bits with
/// `sh = 0` and there is no shift form, so the largest adjustment one instruction can make is 4095 -
/// measured: `sub sp, sp, #4095` assembles and `#4096` is refused. And `sp` has to stay sixteen-byte
/// aligned at every point a callee can see it, so every chunk and the remainder must be a multiple of
/// sixteen. 4080 is the largest multiple of sixteen at most 4095, which is why it is the chunk: 4095
/// would leave `sp` eight bytes out of alignment and the next call would read a frame from the wrong
/// place, silently. Frames are already rounded up to sixteen, so the remainder is one too.
///
/// The register form is not an alternative: it refuses `sp` as a source by name.
fn frame_adjust(direction: &str, frame: u64) -> String {
    let mut text = String::new();
    let mut left = frame;
    while left > 0 {
        let chunk = left.min(4080);
        text.push_str(&format!("    {direction} sp, sp, #{chunk}\n"));
        left -= chunk;
    }
    text
}

/// The instructions that put `value` in `register`: a `mov` for what fits in sixteen bits and a
/// `movz`/`movk` pair for what does not, because the immediate a `mov` takes is the narrow one.
fn mov_wide(register: &str, value: usize) -> String {
    if value <= 0xFFFF {
        return format!("mov {register}, #{value}");
    }
    // `movz` writes one halfword and zeroes the rest, and each `movk` fills another one: the first
    // non-zero halfword is the `movz`, so a register is never written twice for a zero, and the
    // halfwords after it are filled whether they are zero or not. A negative constant arrives here as
    // its two's complement, which is the bit pattern the register has to hold.
    let mut text = String::new();
    let mut started = false;
    for shift in [0u32, 16, 32, 48] {
        let chunk = (value >> shift) & 0xFFFF;
        if !started {
            if chunk == 0 && shift != 48 {
                continue;
            }
            text.push_str(&format!("movz {register}, #{chunk}"));
            if shift > 0 {
                text.push_str(&format!(", lsl #{shift}"));
            }
            started = true;
        } else {
            text.push_str(&format!("\n    movk {register}, #{chunk}, lsl #{shift}"));
        }
    }
    text
}

/// `yev_write_errno`: the positive errno in `x0`, written to the standard error as the interpreter
/// writes it - the word for the number from `crate::native::ERRNO_CAUSES`, then " (os error N)" and
/// a newline - and the caller decides what to do next.
///
/// It is a routine rather than a tail of the open refusal because a read that fails deserves the same
/// sentence: a refusal that gives a number and no reason is the defect this table exists to remove,
/// and it would be one whatever call it came from.
pub fn errno_writer() -> String {
    let mut text = String::new();
    text.push_str("yev_write_errno:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    // The number is kept in the frame because the digits routine uses `x9` for its own buffer: the
    // first version printed the number twice and the second print was the digits routine's leftovers.
    text.push_str("    str x0, [sp, #8]\n");
    // The dispatch and the stubs work in `x9`; the argument register is copied here, so a caller puts
    // the number in `x0` and nothing it holds afterwards depends on this routine.
    text.push_str("    mov x9, x0\n");
    for (number, _) in crate::native::ERRNO_CAUSES {
        text.push_str(&format!(
            "    cmp x9, #{number}\n    b.eq yev_errno_{number}\n"
        ));
    }
    text.push_str("    b yev_errno_unknown\n");
    for (number, cause) in crate::native::ERRNO_CAUSES {
        text.push_str(&format!("yev_errno_{number}:\n"));
        text.push_str("    mov x0, #2\n");
        text.push_str(&format!("    adr x1, yev_cause_{number}\n"));
        text.push_str(&format!("    mov x2, #{}\n", cause.len()));
        text.push_str("    bl yev_write\n");
        text.push_str("    b yev_errno_number\n");
    }
    // "Unknown error <n> (os error <n>)": the number comes before the parentheses, which is the
    // sentence `native.rs` states for a number the table does not name. The head carries the trailing
    // space that separates it from the number.
    text.push_str("yev_errno_unknown:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cause_unknown\n");
    text.push_str("    mov x2, #14\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("yev_errno_number:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_errno_open\n");
    text.push_str("    mov x2, #11\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_errno_close\n");
    text.push_str("    mov x2, #2\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    ret\n");
    text
}

/// The two pieces of the refusal message, in `.text` beside the other strings for the reason the
/// program's own strings are there: `adr` reaches a name in its own section.
pub fn opener_strings() -> String {
    let mut text = String::new();
    text.push_str("yev_cannot_open:\n    .ascii \"cannot open `\"\n");
    text.push_str("yev_open_colon:\n    .ascii \"`: \"\n");
    text.push_str(&format!(
        "yev_path_too_long:\n    .ascii {}\n",
        crate::yma::ascii_literal("the path is longer than the heap has left\n")
    ));
    text.push_str(&format!(
        "yev_cannot_read:\n    .ascii {}\n",
        crate::yma::ascii_literal("cannot read: ")
    ));
    // The sentence the other two back ends print for YEV5034, from the same constant they print it
    // from: a run that reads too large a file says the same words on every target, and the number
    // after it is this target's limit.
    text.push_str(&format!(
        "yev_read_limit_sentence:\n    .ascii {}\n",
        crate::yma::ascii_literal(crate::native::FILE_SIZE)
    ));
    text.push_str(&format!(
        "yev_heap_full:\n    .ascii {}\n",
        crate::yma::ascii_literal(HEAP_FULL)
    ));
    text.push_str("yev_line_end:\n    .ascii \"\\n\"\n");
    // The sentence the x86 back end writes when a descriptor cannot be written through, from the
    // same words, so a stop on either path reads the same.
    text.push_str(&format!(
        "yev_cannot_write:\n    .ascii {}\n",
        crate::yma::ascii_literal(CANNOT_WRITE)
    ));
    text.push_str(&format!(
        "yev_errno_open:\n    .ascii {}\n",
        crate::yma::ascii_literal(" (os error ")
    ));
    text.push_str(&format!(
        "yev_errno_close:\n    .ascii {}\n",
        crate::yma::ascii_literal(")\n")
    ));
    text.push_str(&format!(
        "yev_cause_unknown:\n    .ascii {}\n",
        crate::yma::ascii_literal("Unknown error ")
    ));
    for (number, cause) in crate::native::ERRNO_CAUSES {
        text.push_str(&format!(
            "yev_cause_{number}:\n    .ascii {}\n",
            crate::yma::ascii_literal(*cause)
        ));
    }
    text
}

/// The region the allocator hands out of, and the word that says how far it has got.
///
/// `.bss` rather than `.text`, because the region is written: a section with no file bytes is mapped
/// writable, and a store into the text would fault. `yev_heap_next` starts at zero, which is what
/// tells the allocator it has not started yet - the linker places the region, so no address is known
/// before the program is linked and none can be written into the file.
pub fn heap() -> String {
    let mut text = String::new();
    text.push_str(".bss\n");
    text.push_str("yev_heap:\n");
    text.push_str(&format!("    .space {HEAP_BYTES}\n"));
    // The end of the region comes before the scratch: the allocator's bound is the heap, and a
    // scratch run placed inside it would be handed out to a program as if it were free.
    text.push_str("yev_heap_end:\n");
    text.push_str("yev_read_scratch:\n");
    text.push_str(&format!("    .space {READ_SCRATCH}\n"));
    // The bump pointer after the scratch is loaded and stored with eight-byte accesses, so the bytes
    // between the scratch and it are however many put it on an eight-byte boundary - from where the
    // region starts, not from the scratch's length alone: the region's size is added first, because
    // a padding that holds only while `HEAP_BYTES` happens to be a multiple of eight is the kind of
    // number that is right today and silently wrong when one constant changes. The scratch itself is
    // never padded: its extra byte is what tells a file of exactly the limit from one past it.
    text.push_str(&format!(
        "    .space {}\n",
        (8 - (HEAP_BYTES + READ_SCRATCH) % 8) % 8
    ));
    text.push_str("yev_heap_next:\n");
    text.push_str("    .space 8\n");
    text
}

/// The region the allocator hands out of: the bytes one read may hold, plus thirty-two kilobytes for
/// the paths and the smaller texts a program allocates around it.
///
/// It is not one page any more, and it is not the language's mebibyte either: it is this target's
/// `READ_LIMIT` plus thirty-two kilobytes, for the reason that constant gives - `adr` reaches one
/// mebibyte, so a region of a mebibyte cannot be named from `.text` by this assembler. The region is
/// mapped but never written unless a program allocates, so the cost is address space, not memory.
pub const HEAP_BYTES: usize = READ_LIMIT + 32 * 1024;

/// The most bytes one `read_text` answers on this target: thirty-two kilobytes, where the
/// interpreter and the x86-64 back end hold a mebibyte.
///
/// The limit is this target's rather than the language's because of how this code names memory:
/// `adr` reaches one mebibyte from the instruction, the region has to be addressable from `.text`,
/// and this assembler has no `adrp` to reach further. A mebibyte of scratch and a mebibyte of heap
/// put the region past that reach and the linker refuses the program (YEV6033, measured: the `adr`
/// reached 2170589 bytes). The proposal is Q-23 in `docs/spec/OPEN-QUESTIONS.md`: add `adrp` and
/// the low-twelve relocation, and the limit becomes the language's.
pub const READ_LIMIT: usize = 32 * 1024;

/// The bytes a read fills before the allocation it answers: one more than a call answers, so a file
/// of exactly the limit is told apart from a file that goes on past it.
pub const READ_SCRATCH: usize = READ_LIMIT + 1;

/// The largest block one allocation can be: the region less the eight-byte count word in front of a
/// block. At the region's present size that is 65528.
///
/// Not the region's size. A block of `HEAP_BYTES` would put its own bytes over `yev_heap_next`, which
/// sits immediately after the region, so the allocator checks the bound before it stores the count
/// word and stops the run with the heap-full sentence rather than reading the program's data as its
/// bump pointer. The number is written down once, here, and the tests that pin the boundary build
/// their constants from this one: the largest block is accepted, and the region's own size is
/// refused.
pub const MAX_ALLOCATION: usize = HEAP_BYTES - 8;

/// What a run says when an allocation does not fit in the region. Nothing is freed, so this is
/// reached by a program that allocates enough, and the sentence names the reason a program can act
/// on rather than the number of bytes it wanted.
pub const HEAP_FULL: &str = "the heap is full\n";

/// What a run says when a write fails: the x86 back end's words for a descriptor that cannot be
/// written through, which is what `write` answers on a handle opened for reading.
pub const CANNOT_WRITE: &str = "cannot write through a file\n";

pub fn routines() -> String {
    let mut text = String::new();
    // `yev_write`: the write call, with the descriptor, the buffer and the length already in `x0`,
    // `x1` and `x2`. `__NR_write` is 64 in `asm-generic/unistd.h`, which is where `EXIT`'s 93 comes
    // from as well. The x86 routine is the same three instructions with a different number in a
    // different register, and the call returns the count written in `x0`, which nothing here reads.
    // `yev_write`: the descriptor in `x0`, the buffer in `x1`, the count in `x2`, written until the
    // count is consumed. A write may take less than it was given, and the two callers that would
    // show it are the number printer, where `12` would become `1` - a valid different number - and
    // `write_text`, where the file would be silently short and the program would carry on. A failed
    // call is not a short write: the run stops with the sentence the x86 back end writes for a
    // descriptor that cannot be written through, because a program that carries on after it is
    // answering a question about a file that was never written.
    text.push_str("yev_write:\n");
    text.push_str("1:\n");
    text.push_str("    cbz x2, 2f\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::WRITE));
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.le yev_write_failed\n");
    text.push_str("    add x1, x1, x0\n");
    text.push_str("    sub x2, x2, x0\n");
    text.push_str("    b 1b\n");
    text.push_str("2:\n");
    text.push_str("    ret\n");
    text.push_str("yev_write_failed:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_write\n");
    text.push_str(&format!("    mov x2, #{}\n", CANNOT_WRITE.len()));
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::WRITE));
    text.push_str("    svc #0\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    // `yev_print_i64`: the value in `x0`, written to the standard output.
    //
    // The x86 routine keeps its digits in a 64-byte frame below `%rbp` and writes them backwards
    // from the end; this one keeps them in a 64-byte frame below `sp` and writes them backwards
    // from its last byte. The frame is 64 bytes because the longest value is 19 digits and a sign
    // is one more, so the buffer cannot be overrun; it is a multiple of 16 so the stack stays
    // aligned for the call the routine makes.
    // The integer routine takes its descriptor in `x16` rather than in a literal, so the same digits
    // go to the standard output for a program and to the standard error for a refusal: the x86
    // runtime keeps two routines for the two streams, and one body with the descriptor in a register
    // is the same behaviour without the copy.
    text.push_str("yev_print_i64:\n");
    text.push_str("    mov x16, #1\n");
    text.push_str("    b yev_print_i64_to\n");
    text.push_str("yev_print_i64_err:\n");
    text.push_str("    mov x16, #2\n");
    text.push_str("yev_print_i64_to:\n");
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
    text.push_str("    mov x0, x16\n");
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
    // What each function answers, by name: a call's result is the callee's result type, and without
    // this map the only thing the arm could say about it was that it arrived in a register - which is
    // the ABI's fact, not the value's kind.
    let results: std::collections::HashMap<String, Type> = module
        .functions
        .iter()
        .map(|function| (function.name.clone(), function.result.clone()))
        .collect();
    for function in &module.functions {
        text.push_str(&body(function, &mut strings, &results)?);
    }
    // The allocator and the heap it hands out of, together: `routines()` is the printing runtime
    // alone, because a caller that writes its own program supplies its own sections and would
    // otherwise get a reference to a heap it never emitted (tests/aarch64_print.rs does exactly
    // that, and the first run of this change refused to link it).
    text.push_str(&allocator());
    text.push_str(&opener());
    text.push_str(&errno_writer());
    text.push_str(&reader());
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
    // Each string is its length in eight bytes and then its bytes, the shape a text has at run time:
    // one representation for a literal and for a text a program read, so an arm that prints or writes
    // one does not have to know which it was given, and a callee can read the length of the text it
    // was passed. The word is little-endian, which is the target's order.
    // Each literal is its length word and its bytes, and then padding to eight bytes, so the next
    // literal's word is eight-aligned and the `ldr` that reads a length never runs unaligned. The
    // padding is derived from the length rather than written as a fixed number of bytes, and it is
    // the same rule the heap's pad follows: an alignment that holds because the code in front of it
    // happens to end on a boundary is not an alignment, it is a coincidence - adding one instruction
    // to a runtime routine would move every literal onto a different one.
    // The first literal is anchored too. A literal's own bytes are padded so the next one is
    // aligned, which makes every literal after the first aligned relative to the first - and leaves
    // the first one wherever the instructions in front of it happened to end. Measured: `print("a")`
    // put `yev_string_0` at 0x59c, four modulo eight, and so did a literal passed as a `String`
    // parameter and the path in the read-text program. So the padding before the first literal is
    // computed from the byte offset the section has reached, which is why the emitter counts bytes
    // rather than lines: the assembler has no `.align`, and a pad that is not computed from the
    // offset is the same coincidence one level up.
    if !strings.is_empty() {
        let offset = section_bytes(&text);
        let pad = (8 - offset % 8) % 8;
        if pad > 0 {
            text.push_str(&format!("    .space {pad}\n"));
        }
    }
    for (label, text_of_string) in &strings {
        let length = text_of_string.len();
        text.push_str(&format!(
            "{label}:\n    .quad {length}\n    .ascii {}\n",
            crate::yma::ascii_literal(text_of_string)
        ));
        let pad = (8 - length % 8) % 8;
        if pad > 0 {
            text.push_str(&format!("    .space {pad}\n"));
        }
    }
    text.push_str(&runtime_strings());
    text.push_str(&opener_strings());
    // The heap last and in its own section: a section's bytes are placed as one, and a writable
    // region in the middle of the code would put the instructions after it off their four-byte
    // boundary and take the reach of every `adr` that crosses it with them.
    text.push_str(&heap());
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

/// The label a function is written as.
///
/// The separator is a dot, and a dot is the one character a source identifier cannot contain: a
/// program may write `fn show`, `fn show_b0` or `fn write`, and none of them can write a dot. So a
/// generated label can never collide with a name a program writes, which is what an underscore
/// separator would allow - `yev_show_b0` is both a block label of `show` and the symbol of a
/// function called `show_b0`.
fn entry(name: &str) -> String {
    format!("yev.{name}")
}

/// What a value is, for the print that reads it: an integer, a boolean, or a string whose bytes
/// are at a label and whose length the emitter counted.
#[derive(Clone)]
enum Kind {
    Int,
    /// A `Float64`: sixty-four bits that are a number only when something reads them as one.
    Float,
    Bool,
    Str {
        label: String,
        length: usize,
    },
    /// A text the program produced at run time: the pointer is in the slot and the count that was
    /// read is in the eight bytes before the bytes.
    Text,
}

/// One function's assembly.
///
/// Every value lives in a stack slot rather than in a register. A call clobbers the registers a
/// value could be in - the argument registers are the caller's to lose - so a value that has to
/// survive a call cannot be held in one. A slot costs a store and a load and removes the question.
fn body(
    function: &Function,
    strings: &mut Vec<(String, String)>,
    results: &std::collections::HashMap<String, Type>,
) -> Result<String, Diagnostic> {
    // The frame: the link register first, then one eight-byte slot per value, rounded up to a
    // multiple of sixteen because the AArch64 procedure call standard requires the stack pointer to
    // be sixteen-byte aligned at every point a caller or callee can see it.
    // Every instruction that answers a value gets a slot, and this list has to match the arms below
    // that store one. It is written by hand because the compiler cannot check it: an arm that stores
    // to a slot for an instruction missing here writes into whatever slot the next value took, which
    // is how `Inst::Open`'s handle had nowhere to live until a write of it was refused.
    // `tests/aarch64_encoding.rs` reads this list and the arms and refuses a new arm that is not in it.
    let mut slots: std::collections::HashMap<ValueId, usize> = std::collections::HashMap::new();
    let mut kinds: std::collections::HashMap<ValueId, Kind> = std::collections::HashMap::new();
    for block in &function.blocks {
        for instruction in &block.insts {
            if let Inst::Param { dst, .. }
            | Inst::Const { dst, .. }
            | Inst::Call { dst, .. }
            | Inst::Bin { dst, .. }
            | Inst::Open { dst, .. }
            | Inst::ReadText { dst, .. }
            | Inst::Copy { dst, .. }
            | Inst::Phi { dst, .. } = instruction
            {
                let slot = slots.len() + 1;
                slots.insert(*dst, slot);
            }
        }
    }
    let frame = ((16 + 8 * (slots.len() + 1)) as u64).div_ceil(16) * 16;
    let offset_of = |slot: usize| -> u64 { 8 * slot as u64 };

    let mut text = String::new();
    text.push_str(&format!("{}:\n", entry(&function.name)));
    // The frame is built in chunks that fit the immediate: the immediate a `sub` takes is twelve
    // bits, and a function with six hundred values has a frame of 4832, which the encoder refused as
    // "`sub` with 3 operands is not a form this assembler has" - a sentence about the operand count
    // for a fault in the range. The register form is not the way out either: `sp` is not one of the
    // registers that form takes, which its own refusal says.
    text.push_str(&frame_adjust("sub", frame));
    text.push_str("    str x30, [sp]\n");

    // A phi is a value the block was entered with, one per block that can enter it, and the store
    // that gives it its value belongs to the block that leaves - not to the join, which is reached
    // from several places and cannot know which. So the phis are collected by the block they belong
    // to, and the terminators write the slots of the block they are about to enter.
    let mut phis: Phis = std::collections::HashMap::new();
    for block in &function.blocks {
        for instruction in &block.insts {
            if let Inst::Phi { dst, incoming, .. } = instruction {
                phis.entry(block.id)
                    .or_default()
                    .push((*dst, incoming.clone()));
            }
        }
    }
    for block in &function.blocks {
        // Every block has a name, because a branch names the block it goes to: the first block is
        // where the function starts and the others are reached only by a branch.
        text.push_str(&format!("{}.b{}:\n", entry(&function.name), block.id.0));
        for instruction in &block.insts {
            match instruction {
                Inst::Param { dst, index } => {
                    // The first eight integer arguments arrive in x0 to x7, in order, which is what
                    // the procedure call standard says and what the caller below relies on.
                    if *index >= 8 {
                        return Err(refusal(format!(
                            "parameter {} of `{}`: this back end passes the first eight in \
                             registers, and the ones after that on the stack, which it does not \
                             write yet",
                            index, function.name
                        )));
                    }
                    let slot = slots[dst];
                    text.push_str(&format!("    str x{}, [sp, #{}]\n", index, offset_of(slot)));
                    // The kind is the parameter's type, not the register it arrived in: an argument
                    // is a value, and what a register holds says nothing about what the value is.
                    match function.params.get(*index) {
                        Some(Type::I64) => {
                            kinds.insert(*dst, Kind::Int);
                        }
                        Some(Type::Bool) => {
                            kinds.insert(*dst, Kind::Bool);
                        }
                        // A text argument is a pointer with its length in the eight bytes before it:
                        // a literal is emitted that way and so is a text the program read, so a
                        // callee reads the length from the value it was given.
                        Some(Type::String) => {
                            kinds.insert(*dst, Kind::Text);
                        }
                        _ => {}
                    }
                }
                Inst::Const { dst, value } => {
                    let slot = slots[dst];
                    match value {
                        Constant::Int(number) => {
                            // A constant is materialised, not refused: the immediate a `mov` takes is
                            // sixteen bits, and an integer is sixty-four, so the value is built from
                            // its halfwords. Refusing here made `print(100000000)` a program this
                            // target could not compile, in a sentence about the immediate width
                            // rather than about the language.
                            text.push_str(&format!(
                                "    {}\n",
                                mov_wide("x9", *number as u64 as usize)
                            ));
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
                            kinds.insert(*dst, Kind::Int);
                        }
                        Constant::Bool(value) => {
                            text.push_str(&format!("    mov x9, #{}\n", u8::from(*value)));
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
                            kinds.insert(*dst, Kind::Bool);
                        }
                        Constant::Str(text_of_string) => {
                            let length = text_of_string.len();
                            if !(0..=0xFFFF).contains(&length) {
                                return Err(refusal(format!(
                                    "a string of {length} bytes in `{}` does not fit the \
                                     immediate a length is loaded with",
                                    function.name
                                )));
                            }
                            // The label names the length word, and the slot holds the address of
                            // the first byte: a literal and a text this back end produced at run
                            // time are then one representation - a pointer with the count in the
                            // eight bytes before it - so a text can cross a call and a callee can
                            // read its length. The count is the bytes, not the characters, which is
                            // what `yev_write` wants.
                            let label = format!("yev_string_{}", strings.len());
                            strings.push((label.clone(), text_of_string.clone()));
                            text.push_str(&format!("    adr x9, {label}\n"));
                            text.push_str("    add x9, x9, #8\n");
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
                            kinds.insert(*dst, Kind::Str { label, length });
                        }
                        Constant::Float(number) => {
                            // The bits, not the value: nothing in this back end reads them as a
                            // number yet, and the kind is what tells every arm that it must not
                            // treat them as one. A float is sixty-four bits, so it is materialised
                            // the way any wide constant is.
                            text.push_str(&format!(
                                "    {}\n",
                                mov_wide("x9", number.to_bits() as usize)
                            ));
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
                            kinds.insert(*dst, Kind::Float);
                        }
                        other => {
                            return Err(refusal(format!(
                                "a constant of {other:?} in `{}`, which this back end does not \
                                 write",
                                function.name
                            )))
                        }
                    }
                }
                Inst::Bin {
                    dst, op, lhs, rhs, ..
                } => {
                    let (Some(left), Some(right)) = (slots.get(lhs), slots.get(rhs)) else {
                        return Err(refusal(format!(
                            "a computation on a value `{}` never computed",
                            function.name
                        )));
                    };
                    // A text the program read at run time is a pointer in its slot: adding it or
                    // comparing it as one answers a number that is not what the program asked for,
                    // and a valid encoding of a different program is the class this back end refuses
                    // rather than emits. The interpreter concatenates and compares by value; this
                    // back end does neither yet, and says so by name.
                    if matches!(kinds.get(lhs), Some(Kind::Text))
                        || matches!(kinds.get(rhs), Some(Kind::Text))
                    {
                        return Err(refusal(format!(
                            "`{op:?}` on a text this program read at run time, in `{}`: this back end \
                             has no concatenation and no comparison by value for one yet",
                            function.name
                        )));
                    }
                    // A float operand is refused before a mnemonic is chosen: the arithmetic arm
                    // picks add, sub or mul from the operation alone and stamps the result an
                    // integer, so a float reaching it would be multiplied as a bit pattern and
                    // answer a number that is not the value. With a float constant carrying a kind,
                    // this check is what keeps the patch from being a regression.
                    if matches!(kinds.get(lhs), Some(Kind::Float))
                        || matches!(kinds.get(rhs), Some(Kind::Float))
                    {
                        return Err(refusal(format!(
                            "`{op:?}` on a float in `{}`: this back end has no float arithmetic \
                             yet, and a bit pattern is not a number",
                            function.name
                        )));
                    }
                    // A value whose kind is unknown is one this back end has no representation for.
                    // Adding or comparing one answers a number that is not what the program asked
                    // for, so it is refused here rather than emitted.
                    if !kinds.contains_key(lhs) || !kinds.contains_key(rhs) {
                        return Err(refusal(format!(
                            "`{op:?}` on a value whose kind this back end does not know, in `{}`: a \
                             text parameter or a text a call answered has an address here and no \
                             length, so no operation on it can be written",
                            function.name
                        )));
                    }
                    // A comparison answers a boolean, and it is written the long way: compare,
                    // take zero, and set one only on the arm the condition names. The condition
                    // codes are the manual's (C1.2.4): LT 11, LE 13, GT 12, GE 10, EQ 0, NE 1.
                    let comparison = match op {
                        crate::yir::Op::Lt => Some("lt"),
                        crate::yir::Op::Le => Some("le"),
                        crate::yir::Op::Eq => Some("eq"),
                        crate::yir::Op::NotEq => Some("ne"),
                        _ => None,
                    };
                    if let Some(condition) = comparison {
                        let taken = format!("{}.cmp{}", entry(&function.name), slots[dst]);
                        text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*left)));
                        text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(*right)));
                        text.push_str("    cmp x9, x10\n");
                        text.push_str("    mov x11, #0\n");
                        text.push_str(&format!("    b.{condition} {taken}\n"));
                        text.push_str("    b 1f\n");
                        text.push_str(&format!("{taken}:\n"));
                        text.push_str("    mov x11, #1\n");
                        text.push_str("1:\n");
                        text.push_str(&format!("    str x11, [sp, #{}]\n", offset_of(slots[dst])));
                        kinds.insert(*dst, Kind::Bool);
                        continue;
                    }
                    let mnemonic = match op {
                        crate::yir::Op::Add => "add",
                        crate::yir::Op::Sub => "sub",
                        crate::yir::Op::Mul => "mul",
                        other => {
                            return Err(refusal(format!(
                                "the operation {other:?} in `{}`, which this back end does not \
                                 write",
                                function.name
                            )))
                        }
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*left)));
                    text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(*right)));
                    text.push_str(&format!("    {mnemonic} x9, x9, x10\n"));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slots[dst])));
                    kinds.insert(*dst, Kind::Int);
                }
                Inst::Call {
                    dst,
                    function: callee,
                    args,
                    ..
                } => {
                    if args.len() > 8 {
                        return Err(refusal(format!(
                            "a call of `{callee}` with {} arguments: this back end passes the \
                             first eight in registers and the rest on the stack, which it does not \
                             write yet",
                            args.len()
                        )));
                    }
                    for (index, argument) in args.iter().enumerate() {
                        let Some(slot) = slots.get(argument) else {
                            return Err(refusal(format!(
                                "a call passing a value `{}` never computed",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    ldr x{index}, [sp, #{}]\n", offset_of(*slot)));
                    }
                    text.push_str(&format!("    bl {}\n", entry(callee)));
                    if let Some(slot) = slots.get(dst) {
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*slot)));
                        // The result's kind is the callee's result type. A text result is left
                        // without a kind for the same reason a text parameter is: the callee answers
                        // an address and not the length, so anything that reads it is refused by
                        // name instead of reading eight bytes that are not a count.
                        match results.get(callee) {
                            Some(Type::I64) => {
                                kinds.insert(*dst, Kind::Int);
                            }
                            Some(Type::Bool) => {
                                kinds.insert(*dst, Kind::Bool);
                            }
                            // The callee answers a text's pointer, and the length is in the eight
                            // bytes before it, so the result is the same shape a parameter is.
                            Some(Type::String) => {
                                kinds.insert(*dst, Kind::Text);
                            }
                            _ => {}
                        }
                    }
                }
                Inst::Phi { dst, ty, .. } => {
                    // The store was written by the block that entered this one, so the arm writes
                    // nothing: it records what the slot now holds. A phi that emitted a store here
                    // would store whatever the last predecessor left, which is the defect the whole
                    // instruction exists to avoid.
                    let kind = match ty {
                        Type::I64 => Some(Kind::Int),
                        Type::Bool => Some(Kind::Bool),
                        Type::String => Some(Kind::Text),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        kinds.insert(*dst, kind);
                    }
                }
                Inst::Copy { dst, value } => {
                    let Some(slot) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a copy in `{}` that no slot was given to",
                            function.name
                        )));
                    };
                    let Some(source) = slots.get(value) else {
                        return Err(refusal(format!(
                            "a copy in `{}` of a value `{}` never computed",
                            function.name, function.name
                        )));
                    };
                    // The kind is the source's, because a copy of a value is that value: a slot
                    // holds the same bits and the same kind says what they mean. A source whose
                    // kind this back end does not know is refused rather than copied, because
                    // copying it would hand the unknown kind on to an arm that has no check for it -
                    // the defect the parameter and call arms had, moved one instruction along.
                    let Some(kind) = kinds.get(value).cloned() else {
                        return Err(refusal(format!(
                            "a copy in `{}` of a value whose kind this back end does not know: the \
                             value has a slot and nothing that says what it holds",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*source)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*slot)));
                    kinds.insert(*dst, kind);
                }
                Inst::ReadText { dst, file } => {
                    let Some(slot) = slots.get(file) else {
                        return Err(refusal(format!(
                            "a read of a handle `{}` never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                    text.push_str("    bl yev_read_text\n");
                    let Some(dst_slot) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a text in `{}` that no slot was given to",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*dst_slot)));
                    kinds.insert(*dst, Kind::Text);
                }
                Inst::Open { dst, path, create } => {
                    // A path is a text, and a text is a pointer with its length in front of it -
                    // whether it was a literal or something the program read or was passed. Both
                    // shapes are the same now, so both are accepted here.
                    let (path_pointer, path_length) = match kinds.get(path) {
                        Some(Kind::Str { label, length }) => (
                            format!("    adr x0, {label}\n    add x0, x0, #8\n"),
                            format!("    mov x1, #{length}\n"),
                        ),
                        Some(Kind::Text) => {
                            let Some(slot) = slots.get(path) else {
                                return Err(refusal(format!(
                                    "a path in `{}` that no slot was given to",
                                    function.name
                                )));
                            };
                            (
                                format!(
                                    "    ldr x0, [sp, #{}]\n    sub x9, x0, #8\n    ldr x1, [x9]\n",
                                    offset_of(*slot)
                                ),
                                String::new(),
                            )
                        }
                        _ => {
                            return Err(refusal(format!(
                                "an open in `{}` of a path that is not a text this back end writes",
                                function.name
                            )))
                        }
                    };
                    text.push_str(&path_pointer);
                    text.push_str(&path_length);
                    text.push_str(&format!("    mov x2, #{}\n", if *create { 577 } else { 0 }));
                    text.push_str("    bl yev_open\n");
                    // A handle with nowhere to live would be dropped without a word, and the write
                    // that used it would be refused later as something else entirely.
                    let Some(slot) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a handle in `{}` that no slot was given to",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*slot)));
                    kinds.insert(*dst, Kind::Int);
                }
                Inst::WriteText { file, text: value } => {
                    // A text the program read at run time is written the way it is printed: the
                    // pointer is in the slot and the count is in the eight bytes before the bytes.
                    if let (Some(file_slot), Some(Kind::Text)) = (slots.get(file), kinds.get(value))
                    {
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*file_slot)));
                        let value_slot = slots[value];
                        text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(value_slot)));
                        text.push_str("    sub x3, x1, #8\n");
                        text.push_str("    ldr x2, [x3]\n");
                        text.push_str("    bl yev_write\n");
                        continue;
                    }
                    let (Some(file_slot), Some(Kind::Str { label, length })) =
                        (slots.get(file), kinds.get(value).cloned())
                    else {
                        return Err(refusal(format!(
                            "a write of a text that is not a text this back end writes, in `{}`",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*file_slot)));
                    text.push_str(&format!("    adr x1, {label}\n"));
                    // Past the length word: the label names the word, and the bytes follow it.
                    text.push_str("    add x1, x1, #8\n");
                    text.push_str(&format!("    mov x2, #{length}\n"));
                    text.push_str("    bl yev_write\n");
                }
                Inst::Release { file, close } => {
                    if *close {
                        if let Some(slot) = slots.get(file) {
                            text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                            text.push_str("    bl yev_close\n");
                        }
                    }
                }
                Inst::Print { values } => {
                    if values.len() != 1 {
                        return Err(refusal(format!(
                            "a print of {} values in `{}`, and this back end prints one",
                            values.len(),
                            function.name
                        )));
                    }
                    let value = values[0];
                    let Some(slot) = slots.get(&value) else {
                        return Err(refusal(format!(
                            "a print of a value `{}` never computed",
                            function.name
                        )));
                    };
                    match kinds.get(&value) {
                        Some(Kind::Int) => {
                            text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                            text.push_str("    bl yev_print_i64\n");
                        }
                        Some(Kind::Text) => {
                            text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*slot)));
                            text.push_str("    sub x3, x1, #8\n");
                            text.push_str("    ldr x2, [x3]\n");
                            text.push_str("    mov x0, #1\n");
                            text.push_str("    bl yev_write\n");
                        }
                        Some(Kind::Float) => {
                            return Err(refusal(format!(
                                "a print of a float in `{}`: this back end has no float formatter \
                                 yet, and the bits are not the number",
                                function.name
                            )));
                        }
                        Some(Kind::Bool) => {
                            text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                            text.push_str("    bl yev_print_bool\n");
                        }
                        Some(Kind::Str { label, length }) => {
                            let (label, length) = (label.clone(), *length);
                            text.push_str(&format!("    adr x1, {label}\n"));
                            text.push_str("    add x1, x1, #8\n");
                            text.push_str(&format!("    mov x2, #{length}\n"));
                            text.push_str("    mov x0, #1\n");
                            text.push_str("    bl yev_write\n");
                        }
                        None => {
                            return Err(refusal(format!(
                                "a print of a value whose kind this back end does not know, in \
                                 `{}`",
                                function.name
                            )))
                        }
                    }
                }
                Inst::Branch {
                    cond,
                    then_block,
                    else_block,
                } => {
                    let Some(slot) = slots.get(cond) else {
                        return Err(refusal(format!(
                            "a branch on a value `{}` never computed",
                            function.name
                        )));
                    };
                    // A boolean is a slot holding zero or one, so the test is against zero and the
                    // two arms are named blocks: a branch to a name is a relocation the linker
                    // fills, and a block label is a name in the same section.
                    // `cbnz` reads the register, so no comparison comes before it: a boolean is
                    // a slot holding zero or one and a non-zero value takes the then arm.
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*slot)));
                    // The two edges write different phi slots before they leave, so the condition
                    // jumps over the else edge's stores to the then edge's: the conditional jump is
                    // immediate, so both arms fit in this block with one label between them. The
                    // label is named from the block it is in rather than numbered, because a numeric
                    // label's scope is the whole section and its failures are silent: a `1f` with
                    // another `1:` nested between it and its target lands on the inner one, and a
                    // `1f` that finds no target in its own routine binds to the next routine's
                    // instead of being refused. Both were measured. A name this emitter derives
                    // cannot be either.
                    let edge = format!("{}.edge{}.then", entry(&function.name), block.id.0);
                    text.push_str(&format!("    cbnz x9, {edge}\n"));
                    phi_stores(&mut text, &phis, &slots, block.id, *else_block, &offset_of);
                    text.push_str(&format!(
                        "    b {}.b{}\n",
                        entry(&function.name),
                        else_block.0
                    ));
                    text.push_str(&format!("{edge}:\n"));
                    phi_stores(&mut text, &phis, &slots, block.id, *then_block, &offset_of);
                    text.push_str(&format!(
                        "    b {}.b{}\n",
                        entry(&function.name),
                        then_block.0
                    ));
                }
                Inst::Jump { target } => {
                    phi_stores(&mut text, &phis, &slots, block.id, *target, &offset_of);
                    text.push_str(&format!("    b {}.b{}\n", entry(&function.name), target.0));
                }
                Inst::Return { value } => {
                    if let Some(value) = value {
                        let Some(slot) = slots.get(value) else {
                            return Err(refusal(format!(
                                "a return of a value `{}` never computed",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                    }
                    text.push_str("    ldr x30, [sp]\n");
                    text.push_str(&frame_adjust("add", frame));
                    text.push_str("    ret\n");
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
