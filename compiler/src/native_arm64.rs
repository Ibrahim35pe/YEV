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
/// What it writes, on the path that returns: `x0`, which is the count in and the pointer out, and
/// `x9` to `x13`, which are its working registers. Nothing else is touched, and every caller relies
/// on that - `yev_open`, `yev_read`, `yev_text_concat` and `text_slice` keep what they need in `x14`
/// to `x17` across the call. The path that stops writes `x0`, `x1` and `x2` as well, and exits, so
/// no caller ever sees it. `aarch64_encoding`'s
/// `the_allocator_writes_the_registers_its_contract_names` reads this function and refuses a version
/// that writes anything else before it stops.
///
/// What it does not do: it never reuses a byte. The advance is rounded up to eight so every pointer
/// it answers is aligned, and the end of the region is checked before the count word is written, so
/// a program that allocates enough stops with the language's own sentence for the end of the arena -
/// `native::MEMORY`, YEV5029 - through `yev_fault`, with a status that is not 0, rather than writing
/// past the region. The region is `HEAP_BYTES` - `READ_LIMIT` plus thirty-two kilobytes - and the
/// size is pinned by `the_arena_this_target_gives_a_run_is_sixty_four_kilobytes`, with the number of
/// turns a program that builds a text in a loop gets out of it pinned beside it by
/// `a_text_built_in_a_loop_stops_where_this_targets_heap_ends`.
/// The routines a set and a map rest on, mirroring the x86-64 ones label for label: a text
/// compared by its bytes, a key compared by the kind its type gives it, a scan for a key and an
/// append that keeps the place a key was first written in.
///
/// The layout is the reference's: the handle points at the count, `[handle - 16]` holds the end of
/// the block so a writer can tell a full one, and the entries start at `handle + 8`, each holding
/// the key's slots and then the value's. A set is a map whose values take no slots, which is why
/// there is one pair of routines and not two.
pub fn map_routines() -> String {
    let mut text = String::new();
    // `yev_text_equal` is the runtime's own, defined with the text routines: a key of kind 2 is
    // compared by it rather than by a second copy of the same loop.
    // `yev_key_equal`: two pointers to keys in `x0` and `x1`, the kind in `x2`. Kind 0 is a whole
    // number and kind 1 a `Bool`, both compared as the word they are; kind 2 is a text, compared by
    // its bytes rather than by its handle.
    text.push_str("yev_key_equal:\n");
    text.push_str("    cmp x2, #2\n");
    text.push_str("    b.hs yev_key_equal_text\n");
    text.push_str("    ldr x9, [x0]\n");
    text.push_str("    ldr x10, [x1]\n");
    text.push_str("    cmp x9, x10\n");
    text.push_str("    b.ne 1f\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    ret\n");
    text.push_str("1:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    ret\n");
    text.push_str("yev_key_equal_text:\n");
    text.push_str("    ldr x0, [x0]\n");
    text.push_str("    ldr x1, [x1]\n");
    text.push_str("    b yev_text_equal\n");
    // `yev_map_find`: the map in `x0`, a pointer to the key in `x1`, the key's slots in `x2`, the
    // value's slots in `x3`, the kind in `x4`. The answer is the entry's index in `x0`, or -1.
    // The entries are scanned in the order they were written (part 10 §10.3).
    text.push_str("yev_map_find:\n");
    text.push_str("    sub sp, sp, #64\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    text.push_str("    str x23, [sp, #40]\n");
    text.push_str("    str x24, [sp, #48]\n");
    text.push_str("    str x25, [sp, #56]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    text.push_str("    mov x22, x4\n");
    text.push_str("    add x21, x2, x3\n");
    text.push_str("    mov x25, #8\n");
    text.push_str("    mul x25, x21, x25\n");
    text.push_str("    ldr x24, [x19]\n");
    text.push_str("    mov x23, #0\n");
    text.push_str("yev_map_find_loop:\n");
    text.push_str("    cmp x23, x24\n");
    text.push_str("    b.hs yev_map_find_none\n");
    text.push_str("    mul x9, x23, x25\n");
    text.push_str("    add x10, x19, #8\n");
    text.push_str("    add x9, x10, x9\n");
    text.push_str("    mov x0, x9\n");
    text.push_str("    mov x1, x20\n");
    text.push_str("    mov x2, x22\n");
    text.push_str("    bl yev_key_equal\n");
    text.push_str("    cbnz x0, yev_map_find_found\n");
    text.push_str("    add x23, x23, #1\n");
    text.push_str("    b yev_map_find_loop\n");
    text.push_str("yev_map_find_found:\n");
    text.push_str("    mov x0, x23\n");
    text.push_str("    b yev_map_find_done\n");
    text.push_str("yev_map_find_none:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    sub x0, x0, #1\n");
    text.push_str("yev_map_find_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    ldr x23, [sp, #40]\n");
    text.push_str("    ldr x24, [sp, #48]\n");
    text.push_str("    ldr x25, [sp, #56]\n");
    text.push_str("    add sp, sp, #64\n");
    text.push_str("    ret\n");
    // `yev_map_insert`: the map in `x0`, the key's pointer in `x1`, its slots in `x2`, the value's
    // slots in `x3`, the kind in `x4` and the value's pointer in `x5`. A key already there keeps
    // the place it was first written in and takes the new value; a new key is appended.
    text.push_str("yev_map_insert:\n");
    text.push_str("    sub sp, sp, #80\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    text.push_str("    str x23, [sp, #40]\n");
    text.push_str("    str x24, [sp, #48]\n");
    text.push_str("    str x25, [sp, #56]\n");
    text.push_str("    str x26, [sp, #64]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    text.push_str("    mov x21, x2\n");
    text.push_str("    mov x22, x3\n");
    text.push_str("    mov x23, x4\n");
    text.push_str("    mov x26, x5\n");
    text.push_str("    bl yev_map_find\n");
    text.push_str("    add x9, x0, #1\n");
    text.push_str("    cbnz x9, yev_map_insert_place\n");
    text.push_str("    ldr x0, [x19]\n");
    text.push_str("    add x9, x0, #1\n");
    text.push_str("    str x9, [x19]\n");
    text.push_str("yev_map_insert_place:\n");
    text.push_str("    add x10, x21, x22\n");
    text.push_str("    mov x17, #8\n");
    text.push_str("    mul x10, x10, x17\n");
    text.push_str("    mul x11, x0, x10\n");
    text.push_str("    add x12, x19, #8\n");
    text.push_str("    add x12, x12, x11\n");
    // Both copies walk a pointer: the assembler takes an address as a base and a displacement, and
    // a scaled index register is neither.
    text.push_str("    mov x13, #0\n");
    text.push_str("    mov x15, x20\n");
    text.push_str("    mov x16, x12\n");
    text.push_str("yev_map_insert_key:\n");
    text.push_str("    cmp x13, x21\n");
    text.push_str("    b.hs yev_map_insert_value_start\n");
    text.push_str("    ldr x14, [x15]\n");
    text.push_str("    str x14, [x16]\n");
    text.push_str("    add x15, x15, #8\n");
    text.push_str("    add x16, x16, #8\n");
    text.push_str("    add x13, x13, #1\n");
    text.push_str("    b yev_map_insert_key\n");
    text.push_str("yev_map_insert_value_start:\n");
    text.push_str("    mov x13, #0\n");
    text.push_str("    mov x15, x26\n");
    text.push_str("yev_map_insert_value:\n");
    text.push_str("    cmp x13, x22\n");
    text.push_str("    b.hs yev_map_insert_done\n");
    text.push_str("    ldr x14, [x15]\n");
    text.push_str("    str x14, [x16]\n");
    text.push_str("    add x15, x15, #8\n");
    text.push_str("    add x16, x16, #8\n");
    text.push_str("    add x13, x13, #1\n");
    text.push_str("    b yev_map_insert_value\n");
    text.push_str("yev_map_insert_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    ldr x23, [sp, #40]\n");
    text.push_str("    ldr x24, [sp, #48]\n");
    text.push_str("    ldr x25, [sp, #56]\n");
    text.push_str("    ldr x26, [sp, #64]\n");
    text.push_str("    add sp, sp, #80\n");
    text.push_str("    ret\n");
    // `yev_map_equal`: two handles in `x0` and `x1`, the key's slots in `x2`, the value's in `x3`
    // and the key's kind in `x4`, answered as one when the two hold the same entries. Two sets are
    // two maps whose values take no slots, so the same routine answers both. The comparison is by
    // content and not by order: every key of the first is looked for in the second, and the value
    // that sits with it is compared slot by slot (part 07 §7.9).
    // `yev_read_file`: the path's bytes in `x0`, its length in `x1`, answered as a run holding the
    // file's count at the run and its bytes after it, or 0 when the file cannot be opened. The
    // reference answers 0 for the same case and for the same reason: whether a file is there is not
    // known before the run, and a program that asks is handed `none` rather than stopped.
    text.push_str("yev_read_file:\n");
    text.push_str("    sub sp, sp, #64\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    // The path with its terminator, because `openat` wants one and a text is not one.
    text.push_str("    add x0, x20, #1\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    mov x21, x0\n");
    text.push_str("    mov x22, #0\n");
    text.push_str("yev_read_file_path:\n");
    text.push_str("    cmp x22, x20\n");
    text.push_str("    b.hs yev_read_file_path_done\n");
    text.push_str("    add x9, x19, x22\n");
    text.push_str("    ldrb w10, [x9]\n");
    text.push_str("    add x9, x21, x22\n");
    text.push_str("    strb w10, [x9]\n");
    text.push_str("    add x22, x22, #1\n");
    text.push_str("    b yev_read_file_path\n");
    text.push_str("yev_read_file_path_done:\n");
    text.push_str("    mov x10, #0\n");
    text.push_str("    add x9, x21, x20\n");
    text.push_str("    strb w10, [x9]\n");
    // `openat` with the current directory, read-only: `AT_FDCWD` is -100 and `__NR_openat` is 56.
    text.push_str("    mov x0, #100\n");
    text.push_str("    neg x0, x0\n");
    text.push_str("    mov x1, x21\n");
    text.push_str("    mov x2, #0\n");
    text.push_str("    mov x3, #0\n");
    text.push_str("    mov x8, #56\n");
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.mi yev_read_file_none\n");
    text.push_str("    mov x21, x0\n");
    text.push_str("    mov x22, #0\n");
    text.push_str("yev_read_file_loop:\n");
    text.push_str("    mov x0, x21\n");
    text.push_str("    adr x1, yev_read_scratch\n");
    text.push_str("    add x1, x1, x22\n");
    text.push_str("    mov x2, #32768\n");
    text.push_str("    sub x2, x2, x22\n");
    text.push_str("    mov x8, #63\n");
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.le yev_read_file_read_done\n");
    text.push_str("    add x22, x22, x0\n");
    text.push_str(&format!("    {}\n", mov_wide("x9", 32768)));
    text.push_str("    cmp x22, x9\n");
    text.push_str("    b.hs yev_read_file_full\n");
    text.push_str("    b yev_read_file_loop\n");
    // A full run is not a file that is too large: one more byte decides it, and only a byte that is
    // there past the end makes the file larger than a run holds. The stop is the reference's, with
    // the sentence and the limit it names.
    text.push_str("yev_read_file_full:\n");
    text.push_str("    mov x0, x21\n");
    text.push_str("    adr x1, yev_read_scratch\n");
    text.push_str(&format!("    {}\n", mov_wide("x2", 32768)));
    text.push_str("    add x1, x1, x2\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    mov x8, #63\n");
    text.push_str("    svc #0\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.le yev_read_file_read_done\n");
    text.push_str("    mov x0, x21\n");
    text.push_str("    mov x8, #57\n");
    text.push_str("    svc #0\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_file_size\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::NO_TABLE_ROOM.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str(&format!("    {}\n", mov_wide("x0", 32768)));
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_line_end\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    text.push_str("yev_read_file_read_done:\n");
    text.push_str("    mov x0, x21\n");
    text.push_str("    mov x8, #57\n");
    text.push_str("    svc #0\n");
    text.push_str("    add x0, x22, #8\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    str x22, [x0]\n");
    text.push_str("    mov x9, #0\n");
    text.push_str("    adr x10, yev_read_scratch\n");
    text.push_str("yev_read_file_copy:\n");
    text.push_str("    cmp x9, x22\n");
    text.push_str("    b.hs yev_read_file_done\n");
    text.push_str("    add x11, x10, x9\n");
    text.push_str("    ldrb w12, [x11]\n");
    text.push_str("    add x11, x0, #8\n");
    text.push_str("    add x11, x11, x9\n");
    text.push_str("    strb w12, [x11]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    b yev_read_file_copy\n");
    text.push_str("yev_read_file_done:\n");
    text.push_str("    b yev_read_file_leave\n");
    text.push_str("yev_read_file_none:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("yev_read_file_leave:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    add sp, sp, #64\n");
    text.push_str("    ret\n");
    // `yev_bytes_to_list`: a run of bytes in `x0`, answered as a list of one slot per byte, laid out
    // the way a list is: the length at the handle and the values after it.
    text.push_str("yev_bytes_to_list:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    ldr x20, [x19]\n");
    text.push_str("    mov x21, #8\n");
    text.push_str("    mul x0, x20, x21\n");
    text.push_str("    add x0, x0, #24\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    mov x21, x0\n");
    text.push_str("    add x0, x0, #16\n");
    text.push_str("    str x20, [x0]\n");
    text.push_str("    add x9, x19, #8\n");
    text.push_str("    add x10, x0, #8\n");
    text.push_str("    mov x11, #0\n");
    text.push_str("yev_bytes_to_list_copy:\n");
    text.push_str("    cmp x11, x20\n");
    text.push_str("    b.hs yev_bytes_to_list_done\n");
    text.push_str("    ldrb w12, [x9]\n");
    text.push_str("    str x12, [x10]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    add x10, x10, #8\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    b yev_bytes_to_list_copy\n");
    text.push_str("yev_bytes_to_list_done:\n");
    text.push_str("    mov x12, #8\n");
    text.push_str("    mul x12, x20, x12\n");
    text.push_str("    add x12, x12, #24\n");
    text.push_str("    add x13, x21, x12\n");
    text.push_str("    sub x14, x0, #16\n");
    text.push_str("    str x13, [x14]\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text.push_str("yev_map_equal:\n");
    text.push_str("    sub sp, sp, #96\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    text.push_str("    str x23, [sp, #40]\n");
    text.push_str("    str x24, [sp, #48]\n");
    text.push_str("    str x25, [sp, #56]\n");
    text.push_str("    str x26, [sp, #64]\n");
    text.push_str("    str x27, [sp, #72]\n");
    text.push_str("    str x28, [sp, #80]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    text.push_str("    mov x21, x2\n");
    text.push_str("    mov x22, x3\n");
    text.push_str("    mov x23, x4\n");
    text.push_str("    ldr x24, [x19]\n");
    text.push_str("    ldr x9, [x20]\n");
    text.push_str("    cmp x24, x9\n");
    text.push_str("    b.ne yev_map_equal_no\n");
    text.push_str("    mov x25, #0\n");
    text.push_str("yev_map_equal_loop:\n");
    text.push_str("    cmp x25, x24\n");
    text.push_str("    b.hs yev_map_equal_yes\n");
    // The key's address in the first map: the handle, the entry, then the key's own slots.
    text.push_str("    add x9, x21, x22\n");
    text.push_str("    mov x10, #8\n");
    text.push_str("    mul x9, x9, x10\n");
    text.push_str("    mul x11, x25, x9\n");
    text.push_str("    add x12, x19, #8\n");
    text.push_str("    add x12, x12, x11\n");
    text.push_str("    mov x0, x20\n");
    text.push_str("    mov x1, x12\n");
    text.push_str("    mov x2, x21\n");
    text.push_str("    mov x3, x22\n");
    text.push_str("    mov x4, x23\n");
    text.push_str("    str x9, [sp, #88]\n");
    text.push_str("    bl yev_map_find\n");
    text.push_str("    ldr x9, [sp, #88]\n");
    text.push_str("    add x10, x0, #1\n");
    text.push_str("    cbz x10, yev_map_equal_no\n");
    // The two values: the first map's entry and the second's, each after its key.
    text.push_str("    mul x11, x25, x9\n");
    text.push_str("    add x12, x19, #8\n");
    text.push_str("    add x12, x12, x11\n");
    text.push_str("    mov x13, #8\n");
    text.push_str("    mul x14, x21, x13\n");
    text.push_str("    add x12, x12, x14\n");
    text.push_str("    mul x11, x0, x9\n");
    text.push_str("    add x15, x20, #8\n");
    text.push_str("    add x15, x15, x11\n");
    text.push_str("    add x15, x15, x14\n");
    text.push_str("    mov x16, #0\n");
    text.push_str("yev_map_equal_slot:\n");
    text.push_str("    cmp x16, x22\n");
    text.push_str("    b.hs yev_map_equal_next\n");
    text.push_str("    ldr x17, [x12]\n");
    text.push_str("    ldr x0, [x15]\n");
    text.push_str("    cmp x17, x0\n");
    text.push_str("    b.ne yev_map_equal_no\n");
    text.push_str("    add x12, x12, #8\n");
    text.push_str("    add x15, x15, #8\n");
    text.push_str("    add x16, x16, #1\n");
    text.push_str("    b yev_map_equal_slot\n");
    text.push_str("yev_map_equal_next:\n");
    text.push_str("    add x25, x25, #1\n");
    text.push_str("    b yev_map_equal_loop\n");
    text.push_str("yev_map_equal_yes:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    b yev_map_equal_done\n");
    text.push_str("yev_map_equal_no:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("yev_map_equal_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    ldr x23, [sp, #40]\n");
    text.push_str("    ldr x24, [sp, #48]\n");
    text.push_str("    ldr x25, [sp, #56]\n");
    text.push_str("    ldr x26, [sp, #64]\n");
    text.push_str("    ldr x27, [sp, #72]\n");
    text.push_str("    ldr x28, [sp, #80]\n");
    text.push_str("    add sp, sp, #96\n");
    text.push_str("    ret\n");
    text
}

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
    // Nothing is freed, so a program that allocates enough reaches this. It is the language's
    // outcome rather than the allocator's: the sentence is the x86-64 back end's own words for the
    // end of the arena, with its code, and it reaches the same `yev_fault` every other fault on this
    // target reaches. Answering a block past the region would be worse than either - the scratch run
    // happens to make those bytes readable, so the program would carry on over its own heap.
    text.push_str("yev_alloc_full:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    adr x1, yev_memory\n");
    text.push_str(&format!("    mov x2, #{}\n", crate::native::MEMORY.len()));
    text.push_str("    mov x0, #2\n");
    text.push_str("    bl yev_write\n");
    // The bytes the run has been handed: `yev_heap_next` is the bump pointer, and zero is the
    // sentinel that says the first block has not been placed, which is nought bytes used.
    text.push_str("    adr x9, yev_heap_next\n");
    text.push_str("    ldr x0, [x9]\n");
    text.push_str("    cbz x0, yev_alloc_full_none\n");
    text.push_str("    adr x10, yev_heap\n");
    text.push_str("    sub x0, x0, x10\n");
    text.push_str("    b yev_alloc_full_used\n");
    text.push_str("yev_alloc_full_none:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("yev_alloc_full_used:\n");
    text.push_str("    bl yev_fault_number\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_memory_of\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::MEMORY_OF.len()
    ));
    text.push_str("    bl yev_write\n");
    // The arena's size as digits in the read-only data: sixty-four kilobytes is past the sixteen
    // bits an immediate is written in, and a number written at compile time needs no instruction.
    text.push_str("    adr x1, yev_memory_size\n");
    text.push_str(&format!("    mov x2, #{}\n", HEAP_BYTES.to_string().len()));
    text.push_str("    mov x0, #2\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    adr x1, yev_memory_newline\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    b yev_fault\n");
    // The number in `x0`, in decimal, on the error stream. The digits are built on the stack and
    // not by `yev_int_text`, which allocates: the arena is what has just run out.
    text.push_str("yev_fault_number:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    add x9, sp, #40\n");
    text.push_str("    mov x10, x9\n");
    text.push_str("    mov x11, #10\n");
    text.push_str("yev_fault_number_loop:\n");
    text.push_str("    udiv x12, x0, x11\n");
    text.push_str("    msub x13, x12, x11, x0\n");
    text.push_str("    add x13, x13, #48\n");
    text.push_str("    sub x10, x10, #1\n");
    text.push_str("    strb w13, [x10]\n");
    text.push_str("    mov x0, x12\n");
    text.push_str("    cbnz x0, yev_fault_number_loop\n");
    text.push_str("    mov x1, x10\n");
    text.push_str("    sub x2, x9, x10\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text
}

/// `yev_fault`: the run ends on the language's terms, naming what happened.
///
/// The sentence is in `x1` and its length in `x2`, and the routine does not return: it writes the
/// bytes to the error stream and exits with a status that is not 0. Every fault on this target comes
/// here, so a fault reads the same wherever it is raised - the x86-64 back end's `yev_fault` is the
/// same routine in the same shape, and the sentences are the same words from `native.rs`.
pub fn fault() -> String {
    let mut text = String::new();
    text.push_str("yev_fault:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text
}

/// `yev_task_no_room`: a spawn that asked for more room than the queue has.
///
/// The sentence names the room and the spawn it refused, and both numbers are the ones the check
/// compared - `x10` is the tail the check read, which is the identity the refused spawn would have
/// been given, so the spawn it names is that number plus one. A refusal that recomputed either
/// number after the fact would be right until the day it was not.
pub fn task_room() -> String {
    let mut text = String::new();
    text.push_str("yev_task_no_room:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x10, [sp, #8]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_room_message\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_ROOM.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str(&format!("    mov x0, #{}\n", crate::native::TASKS));
    text.push_str("    bl yev_int_text\n");
    text.push_str("    bl yev_write_handle\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_room_spawn\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_ROOM_SPAWN.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    add x0, x0, #1\n");
    text.push_str("    bl yev_int_text\n");
    text.push_str("    bl yev_write_handle\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_room_close\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_ROOM_CLOSE.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    // The text a number was written into, on the standard error: the handle is in `x0`, its length
    // in the eight bytes before it.
    text.push_str("yev_write_handle:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    mov x1, x0\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    ldr x2, [x9]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    ret\n");
    text
}

/// `yev_task_report`: who failed, written after a report's own sentence.
///
/// A failure inside a task names the task and the one that spawned it, and a task the program
/// itself started names the program (part 13 §13.4.6). The identity the run is in is `yev_task`,
/// which the drain sets before it calls a task and restores afterwards, and the parent is the queue's
/// own record of it. Identity 0 is the program, and the program writes nothing here.
pub fn task_report() -> String {
    let mut text = String::new();
    text.push_str("yev_task_report:\n");
    text.push_str("    adr x9, yev_task\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    cmp x10, #0\n");
    text.push_str("    b.eq yev_task_report_done\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x10, [sp, #8]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_failed_head\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_FAILED_HEAD.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("    ldr x10, [sp, #8]\n");
    text.push_str("    mov x14, #8\n");
    text.push_str("    mul x15, x10, x14\n");
    text.push_str("    adr x12, yev_task_parent\n");
    text.push_str("    add x12, x12, x15\n");
    text.push_str("    ldr x11, [x12]\n");
    text.push_str("    cmp x11, #0\n");
    text.push_str("    b.eq yev_task_report_program\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_failed_parent\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_FAILED_PARENT.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x10, [sp, #8]\n");
    text.push_str("    mov x14, #8\n");
    text.push_str("    mul x15, x10, x14\n");
    text.push_str("    adr x12, yev_task_parent\n");
    text.push_str("    add x12, x12, x15\n");
    text.push_str("    ldr x0, [x12]\n");
    text.push_str("    bl yev_print_i64_err\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_failed_close\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_FAILED_CLOSE.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    b yev_task_report_out\n");
    text.push_str("yev_task_report_program:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_task_failed_program\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::TASK_FAILED_PROGRAM.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("yev_task_report_out:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("yev_task_report_done:\n");
    text.push_str("    ret\n");
    text
}

/// `yev_drain`: run the queued tasks in the order they were spawned, until the task whose identity
/// is in `x0` has finished. 0 means "until the queue is empty", which is what a run does before it
/// ends.
///
/// A task runs on this stack, in the identity its queue entry gives it, and the identity the caller
/// was running in is restored after it: a task is not a thread, and the frames of the two are one
/// stack, so the frame word is what tells them apart (`docs/ydi.md`).
///
/// The dispatch is generated rather than looked up, because this assembler has no indirect call: the
/// queue holds the number of the function to run and this routine compares it against each site in
/// turn. That is why this routine takes the module while the rest of the runtime does not - it is
/// the one piece of the runtime whose text depends on the program - and why every caller that builds
/// a runtime has to hand it the module it is building for rather than a runtime of its own.
/// Where a field starts inside a value's slots.
///
/// The value's own slot is slot 0 and the fields follow it, each taking the slots its type needs
/// (`slots_of`), so a field's offset is the sum of the widths before it and not its index. A field
/// of a struct whose type is a struct is at its own offset inside that struct's slots, which is the
/// same rule one level down.
fn field_offset(module: &Module, fields: &[Type], index: usize) -> usize {
    1 + fields
        .iter()
        .take(index)
        .map(|ty| crate::native::slots_of(module, ty))
        .sum::<usize>()
}

pub fn drain(module: &Module) -> String {
    let sites = crate::native::spawnable(module);
    let mut text = String::new();
    text.push_str("yev_drain:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    // Everything this routine needs across the call to a task lives in its own frame: the body it
    // calls is a program's function, and nothing says a function preserves a register this routine
    // would rather keep in one.
    text.push_str("yev_drain_loop:\n");
    text.push_str("    adr x9, yev_task_head\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    adr x11, yev_task_tail\n");
    text.push_str("    ldr x12, [x11]\n");
    text.push_str("    cmp x10, x12\n");
    text.push_str("    b.hs yev_drain_out\n");
    text.push_str("    ldr x13, [sp, #8]\n");
    text.push_str("    cmp x13, #0\n");
    text.push_str("    b.eq yev_drain_take\n");
    text.push_str("    mov x14, #8\n");
    text.push_str("    mul x15, x13, x14\n");
    text.push_str("    adr x16, yev_task_done\n");
    text.push_str("    add x16, x16, x15\n");
    text.push_str("    ldr x17, [x16]\n");
    text.push_str("    cmp x17, #0\n");
    text.push_str("    b.ne yev_drain_out\n");
    text.push_str("yev_drain_take:\n");
    text.push_str("    mov x14, #8\n");
    text.push_str("    mul x15, x10, x14\n");
    text.push_str("    adr x16, yev_task_site\n");
    text.push_str("    add x16, x16, x15\n");
    text.push_str("    ldr x16, [x16]\n");
    text.push_str("    add x17, x10, #1\n");
    text.push_str("    str x17, [x9]\n");
    text.push_str("    str x17, [sp, #24]\n");
    text.push_str("    adr x15, yev_task\n");
    text.push_str("    ldr x14, [x15]\n");
    text.push_str("    str x14, [sp, #16]\n");
    text.push_str("    str x17, [x15]\n");
    for (site, _) in sites.iter().enumerate() {
        text.push_str(&format!("    mov x15, #{site}\n"));
        text.push_str("    cmp x16, x15\n");
        text.push_str(&format!("    b.eq yev_drain_site_{site}\n"));
    }
    text.push_str("    b yev_drain_after\n");
    for (site, name) in sites.iter().enumerate() {
        text.push_str(&format!("yev_drain_site_{site}:\n"));
        text.push_str(&format!("    bl {}\n", entry(name)));
        text.push_str("    b yev_drain_after\n");
    }
    text.push_str("yev_drain_after:\n");
    text.push_str("    ldr x17, [sp, #24]\n");
    text.push_str("    mov x14, #8\n");
    text.push_str("    mul x15, x17, x14\n");
    text.push_str("    adr x16, yev_task_done\n");
    text.push_str("    add x16, x16, x15\n");
    text.push_str("    mov x14, #1\n");
    text.push_str("    str x14, [x16]\n");
    text.push_str("    ldr x14, [sp, #16]\n");
    text.push_str("    adr x15, yev_task\n");
    text.push_str("    str x14, [x15]\n");
    text.push_str("    b yev_drain_loop\n");
    text.push_str("yev_drain_out:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text
}

/// `yev_list_grow`: a list's block, made big enough for one more slot.
///
/// A list is a handle with its length at the handle and one word per value after it, and the block
/// in front of it records the bytes it was made with. Growing a list therefore means asking for a
/// block of `24 + 8 * capacity` bytes, and this allocator never moves backwards: it answers a new
/// block and the old one stays where it is. That is why a push copies, and why a program that pushes
/// in a loop fills the heap - every push allocated a block as long as the list was.
///
/// The capacity is read back out of the size word rather than kept in a second word beside it: the
/// size word already says it, since every list block is `24 + 8 * capacity`, and a second copy of a
/// number is a second thing to keep in step. The two reserved words in front of the length stay
/// reserved.
///
/// A block that is the last one is the exception, and it is the whole point: its end is the bump
/// pointer, so growing it is advancing that pointer and rewriting its size word, and the handle
/// comes back unchanged. The caller may only take that path when the operand is dead, which is what
/// `in_place` says - a list is a value, and a block grown under a handle something else still holds
/// would give that other list a longer length too.
pub fn list_grow() -> String {
    let mut text = String::new();
    text.push_str("yev_list_grow:\n");
    // x0 the handle, x1 the slots wanted; answers the handle to write into, the same one when the
    // block grew where it is.
    text.push_str("    sub x9, x0, #24\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    sub x10, x10, #24\n");
    text.push_str("    mov x15, #8\n");
    text.push_str("    udiv x10, x10, x15\n");
    text.push_str("    cmp x10, x1\n");
    text.push_str("    b.hs yev_list_grow_same\n");
    text.push_str("    add x11, x10, x10\n");
    text.push_str("    cmp x11, x1\n");
    text.push_str("    b.hs yev_list_grow_sized\n");
    text.push_str("    mov x11, x1\n");
    text.push_str("yev_list_grow_sized:\n");
    text.push_str("    mov x12, #4\n");
    text.push_str("    cmp x11, x12\n");
    text.push_str("    b.hs yev_list_grow_bytes\n");
    text.push_str("    mov x11, x12\n");
    text.push_str("yev_list_grow_bytes:\n");
    text.push_str("    mov x12, #8\n");
    text.push_str("    mul x12, x11, x12\n");
    text.push_str("    add x12, x12, #24\n");
    // This block's own end: the size word rounded up to eight, past the count word in front of it.
    text.push_str("    ldr x14, [x9]\n");
    text.push_str("    add x14, x14, #7\n");
    text.push_str("    mov x15, #8\n");
    text.push_str("    udiv x14, x14, x15\n");
    text.push_str("    mul x14, x14, x15\n");
    text.push_str("    add x13, x9, #8\n");
    text.push_str("    add x13, x13, x14\n");
    text.push_str("    adr x15, yev_heap_next\n");
    text.push_str("    ldr x16, [x15]\n");
    text.push_str("    cmp x13, x16\n");
    text.push_str("    b.ne yev_list_grow_copy\n");
    text.push_str("    add x13, x9, #8\n");
    text.push_str("    add x13, x13, x12\n");
    text.push_str("    adr x16, yev_heap_end\n");
    text.push_str("    cmp x13, x16\n");
    text.push_str("    b.hi yev_list_grow_copy\n");
    text.push_str("    str x13, [x15]\n");
    text.push_str("    str x12, [x9]\n");
    text.push_str("    ret\n");
    text.push_str("yev_list_grow_same:\n");
    text.push_str("    ret\n");
    // A block that cannot grow where it is: a bigger one, the length word and the values moved, the
    // old block left where it is because nothing here frees.
    // The frame is forty-eight bytes for four saved registers and eight of padding: `bl` reaches
    // `yev_alloc` from here, and a call made with the stack eight bytes off a sixteen-byte boundary
    // is the kind of wrongness that costs nothing today and everything the day something that reads
    // sixteen bytes at a time is added. Every other routine in this file keeps the same rule.
    text.push_str("yev_list_grow_copy:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x19, [sp]\n");
    text.push_str("    str x20, [sp, #8]\n");
    text.push_str("    str x21, [sp, #16]\n");
    text.push_str("    str x30, [sp, #24]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x0, x12\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    add x20, x0, #16\n");
    text.push_str("    ldr x1, [x19]\n");
    text.push_str("    str x1, [x20]\n");
    // The pointers advance rather than index: this assembler's address is a base register and a
    // displacement, and nothing else.
    text.push_str("    add x19, x19, #8\n");
    text.push_str("    add x21, x20, #8\n");
    text.push_str("    mov x2, #0\n");
    text.push_str("yev_list_grow_move:\n");
    text.push_str("    cmp x2, x1\n");
    text.push_str("    b.hs yev_list_grow_moved\n");
    text.push_str("    ldr x3, [x19]\n");
    text.push_str("    str x3, [x21]\n");
    text.push_str("    add x19, x19, #8\n");
    text.push_str("    add x21, x21, #8\n");
    text.push_str("    add x2, x2, #1\n");
    text.push_str("    b yev_list_grow_move\n");
    text.push_str("yev_list_grow_moved:\n");
    text.push_str("    mov x0, x20\n");
    text.push_str("    ldr x19, [sp]\n");
    text.push_str("    ldr x20, [sp, #8]\n");
    text.push_str("    ldr x21, [sp, #16]\n");
    text.push_str("    ldr x30, [sp, #24]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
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
    // A descriptor the tables have no entry for is refused here rather than recorded past their end:
    // the path, length and mode tables are indexed by descriptor and hold `TABLE_ENTRIES` entries.
    text.push_str(&format!("    cmp x0, #{}\n", crate::native::TABLE_ENTRIES));
    text.push_str("    b.hs yev_open_no_room\n");
    // The path this descriptor was opened with, kept by descriptor number: a write the file does not
    // take names the file, and the failure path has only the descriptor. The path is the copy the
    // allocator filled, so it outlives this frame.
    text.push_str("    mov x10, #8\n");
    text.push_str("    mul x11, x0, x10\n");
    text.push_str("    adr x9, yev_open_paths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x12, [sp, #24]\n");
    text.push_str("    str x12, [x9]\n");
    text.push_str("    adr x9, yev_open_lengths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x12, [sp, #8]\n");
    text.push_str("    str x12, [x9]\n");
    // The flags the descriptor was made with: 0 is `open`, which reads, and anything else is a
    // `create`, which writes. The interpreter keeps the same distinction in its handle.
    text.push_str("    adr x9, yev_open_modes\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x12, [sp, #16]\n");
    text.push_str("    str x12, [x9]\n");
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
    text.push_str("yev_open_no_room:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_no_place\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::NO_TABLE_ROOM.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text.push_str("yev_open_failed:\n");
    text.push_str("    str x0, [sp, #40]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_open\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::CANNOT_OPEN_HEAD.len()
    ));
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
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::CANNOT_OPEN_HEAD.len()
    ));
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
    // `yev_write_check`: the descriptor a write is about to be made through, in `x0`. One this
    // program opened for reading stops the run before the call, with the interpreter's sentence and
    // the file's name: the write would otherwise fail with EBADF and the run would say `YEV4035`,
    // which is a different condition and a different code.
    text.push_str("yev_write_check:\n");
    text.push_str("    sub sp, sp, #32\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x10, #8\n");
    text.push_str("    mul x11, x19, x10\n");
    text.push_str("    adr x9, yev_open_modes\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x12, [x9]\n");
    text.push_str("    cbnz x12, yev_write_check_done\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_read_only_head\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::READ_ONLY_HEAD.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x9, yev_open_paths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x1, [x9]\n");
    text.push_str("    adr x9, yev_open_lengths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x2, [x9]\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_read_only_tail\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::READ_ONLY_TAIL.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text.push_str("yev_write_check_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    add sp, sp, #32\n");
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

/// `yev_pf_expand`: a binary value `m * 2^e` as an exact decimal, written into a buffer as one digit
/// per byte, least significant first, with the length and the point answered.
///
/// The digits are the value's, not an approximation of it: every double is `m * 2^e`, so its
/// expansion terminates, and the two ways to reach it are a doubling when `e` is not negative and a
/// multiplication by five when it is. `compiler/src/float_text.rs` says the same in Rust, and this is
/// the same algorithm in the shapes this assembler has - no indexed addressing, so the digit pointer
/// walks, and `w` registers for the bytes.
///
/// `x0` is the buffer, `x1` is `m`, `x2` is `e`; answers `x0` = the length in digits, `x1` = the
/// point. `m` is never zero here: the caller answers zero before it reaches this.
pub fn float_expand() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_expand:\n");
    text.push_str("    mov x8, x0\n");
    text.push_str("    mov x3, #0\n");
    text.push_str("    mov x4, x1\n");
    text.push_str("    mov x5, #10\n");
    // The digits of `m`, least significant first: `udiv` gives the quotient and `msub` the remainder,
    // which is the digit, and the quotient is what the next round divides.
    text.push_str("1:\n");
    text.push_str("    udiv x6, x4, x5\n");
    text.push_str("    msub x7, x6, x5, x4\n");
    text.push_str("    add x7, x7, #48\n");
    text.push_str("    strb w7, [x8]\n");
    text.push_str("    add x8, x8, #1\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("    mov x4, x6\n");
    text.push_str("    cbnz x4, 1b\n");
    text.push_str("    cmp x2, #0\n");
    text.push_str("    b.lt yev_pf_expand_five\n");
    // `e >= 0`: double the digits `e` times. A carry out of the top digit is at most one, because the
    // largest digit doubled plus a carry is nineteen, so one extra digit is all the push can need.
    text.push_str("    mov x9, x2\n");
    text.push_str("2:\n");
    text.push_str("    cbz x9, yev_pf_expand_shifted\n");
    text.push_str("    mov x10, #0\n");
    text.push_str("    mov x11, x0\n");
    text.push_str("    mov x12, x3\n");
    text.push_str("3:\n");
    text.push_str("    cbz x12, 4f\n");
    text.push_str("    ldrb w13, [x11]\n");
    text.push_str("    sub x13, x13, #48\n");
    text.push_str("    add x13, x13, x13\n");
    text.push_str("    add x13, x13, x10\n");
    text.push_str("    mov x14, #10\n");
    text.push_str("    udiv x15, x13, x14\n");
    text.push_str("    msub x16, x15, x14, x13\n");
    text.push_str("    add x16, x16, #48\n");
    text.push_str("    strb w16, [x11]\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    mov x10, x15\n");
    text.push_str("    sub x12, x12, #1\n");
    text.push_str("    b 3b\n");
    text.push_str("4:\n");
    text.push_str("    cbz x10, 5f\n");
    text.push_str("    add x10, x10, #48\n");
    text.push_str("    strb w10, [x11]\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("5:\n");
    text.push_str("    sub x9, x9, #1\n");
    text.push_str("    b 2b\n");
    // `e >= 0` answers the integer's own digits, so the point is the length.
    text.push_str("yev_pf_expand_shifted:\n");
    text.push_str("    mov x0, x3\n");
    text.push_str("    mov x1, x3\n");
    text.push_str("    ret\n");
    // `e < 0`: multiply by five `-e` times. The largest digit times five plus a carry is
    // forty-nine, so again one pushed digit is enough, and the point is the length plus `e`.
    text.push_str("yev_pf_expand_five:\n");
    text.push_str("    neg x9, x2\n");
    text.push_str("6:\n");
    text.push_str("    cbz x9, yev_pf_expand_five_done\n");
    text.push_str("    mov x10, #0\n");
    text.push_str("    mov x11, x0\n");
    text.push_str("    mov x12, x3\n");
    text.push_str("7:\n");
    text.push_str("    cbz x12, 8f\n");
    text.push_str("    ldrb w13, [x11]\n");
    text.push_str("    sub x13, x13, #48\n");
    text.push_str("    mov x14, #5\n");
    text.push_str("    mul x13, x13, x14\n");
    text.push_str("    add x13, x13, x10\n");
    text.push_str("    mov x14, #10\n");
    text.push_str("    udiv x15, x13, x14\n");
    text.push_str("    msub x16, x15, x14, x13\n");
    text.push_str("    add x16, x16, #48\n");
    text.push_str("    strb w16, [x11]\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    mov x10, x15\n");
    text.push_str("    sub x12, x12, #1\n");
    text.push_str("    b 7b\n");
    text.push_str("8:\n");
    text.push_str("    cbz x10, 9f\n");
    text.push_str("    add x10, x10, #48\n");
    text.push_str("    strb w10, [x11]\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("9:\n");
    text.push_str("    sub x9, x9, #1\n");
    text.push_str("    b 6b\n");
    text.push_str("yev_pf_expand_five_done:\n");
    text.push_str("    mov x0, x3\n");
    text.push_str("    add x1, x3, x2\n");
    text.push_str("    ret\n");
    text
}

/// `yev_pf_compare`: two exact decimals compared, answering -1, 0 or 1.
///
/// `x0` = A's digits, `x1` = A's length, `x2` = A's point, `x3` = B's digits, `x4` = B's length,
/// `x5` = B's point. The point decides first, because a decimal with a larger point is larger
/// whatever its digits; then the digits decide from the most significant down, and a digit past its
/// own length is a zero - which is what makes `0.1` and `0.10` equal rather than different, and the
/// reason the shorter one is not padded in memory.
pub fn float_compare() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_compare:\n");
    text.push_str("    cmp x2, x5\n");
    text.push_str("    b.lt yev_pf_compare_less\n");
    text.push_str("    b.gt yev_pf_compare_greater\n");
    // The digits, most significant first, position by position: a position past a string's length
    // reads as zero, which is what right-padding means. The index into the stored bytes is the
    // length less the position less one, because the bytes are least significant first.
    //
    // Measured wrong before this: the loop walked one shared index from the longer length down, so a
    // shorter string was padded on the left instead of the right, and `5` at point zero compared
    // less than `4999...` at point zero. `print(0.5)` came out as `0.50000000000000000`.
    text.push_str("    mov x7, x1\n");
    text.push_str("    cmp x4, x7\n");
    text.push_str("    b.le yev_pf_compare_length\n");
    text.push_str("    mov x7, x4\n");
    text.push_str("yev_pf_compare_length:\n");
    text.push_str("    mov x6, #0\n");
    text.push_str("yev_pf_compare_position:\n");
    text.push_str("    cmp x6, x7\n");
    text.push_str("    b.hs yev_pf_compare_equal\n");
    text.push_str("    mov x9, #48\n");
    text.push_str("    cmp x6, x1\n");
    text.push_str("    b.hs yev_pf_compare_right\n");
    text.push_str("    sub x10, x1, x6\n");
    text.push_str("    sub x10, x10, #1\n");
    text.push_str("    add x10, x0, x10\n");
    text.push_str("    ldrb w9, [x10]\n");
    text.push_str("yev_pf_compare_right:\n");
    text.push_str("    mov x11, #48\n");
    text.push_str("    cmp x6, x4\n");
    text.push_str("    b.hs yev_pf_compare_digits\n");
    text.push_str("    sub x12, x4, x6\n");
    text.push_str("    sub x12, x12, #1\n");
    text.push_str("    add x12, x3, x12\n");
    text.push_str("    ldrb w11, [x12]\n");
    text.push_str("yev_pf_compare_digits:\n");
    text.push_str("    cmp x9, x11\n");
    text.push_str("    b.lo yev_pf_compare_less\n");
    text.push_str("    b.hi yev_pf_compare_greater\n");
    text.push_str("    add x6, x6, #1\n");
    text.push_str("    b yev_pf_compare_position\n");
    text.push_str("yev_pf_compare_greater:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    ret\n");
    text.push_str("yev_pf_compare_equal:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    ret\n");
    // A negative answer is built rather than written, because the immediate a `mov` takes has no
    // sign in it.
    text.push_str("yev_pf_compare_less:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    neg x0, x0\n");
    text.push_str("    ret\n");
    text
}

/// The float formatter as one run of instructions: the expansion, the comparison, the increment,
/// the containment test, the shortest-decimal search, the renderer and the entry that splits the
/// bits. Emitted after the printing runtime rather than inside it, because these routines need the
/// `.bss` state below and a caller that writes its own program supplies its own sections.
pub fn float_routines() -> String {
    let mut text = String::new();
    text.push_str(&float_expand());
    text.push_str(&float_compare());
    text.push_str(&float_increment());
    text.push_str(&float_inside());
    text.push_str(&float_shortest());
    text.push_str(&float_render());
    text.push_str(&float_text());
    text
}

/// `.bss`, because every one of them is written. Two numbers size these buffers and they are not the
/// same number, so both are named. A digit buffer holds digits: the exact expansion of the smallest
/// denormal is `5^1074`, which is 751 digits, and 900 leaves it room. The rendered text is a different
/// length again, because the plain form writes the zeros between the point and the first digit out in
/// full: the smallest denormal renders as 326 characters, and the largest double as 309 digits, so
/// 1200 is ample for it. The words sit after the buffers rather than in registers because the search
/// calls routines that clobber every register it could otherwise keep them in.
///
/// The buffers are the exact decimal of the value, the two midpoints, the two candidates the shortest
/// search builds, the rendered text, and the length and point of each decimal the search reads.
pub fn float_state() -> String {
    let mut text = String::new();
    text.push_str(".bss\n");
    for buffer in [
        "yev_pf_exact",
        "yev_pf_low",
        "yev_pf_high",
        "yev_pf_floor",
        "yev_pf_ceiling",
    ] {
        text.push_str(&format!("{buffer}:\n    .space 900\n"));
    }
    text.push_str("yev_pf_out:\n    .space 1200\n");
    // The call depth this run has reached, counted where the frames are made: the language's limit
    // is a guarantee (part 08 §8.5, part 16 §16.2) and the machine's stack is a different fact.
    text.push_str("yev_depth:\n    .space 8\n");
    for word in [
        "yev_pf_exact_len",
        "yev_pf_exact_point",
        "yev_pf_low_len",
        "yev_pf_low_point",
        "yev_pf_high_len",
        "yev_pf_high_point",
        "yev_pf_inclusive",
    ] {
        text.push_str(&format!("{word}:\n    .space 8\n"));
    }
    text
}

/// `yev_pf_increment`: one more than the decimal at `x0`, whose length is `x1`, carrying as far as
/// it goes. Answers `x0` = the length (unchanged) and `x1` = how much the point moved, 0 or 1.
///
/// The digits are least significant first, so the carry walks upward from index zero. When every
/// digit was a nine the string becomes one followed by zeros and the point moves up by one - the same
/// rule `increment` in `compiler/src/float_text.rs` follows, and the reason the length never grows.
pub fn float_increment() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_increment:\n");
    text.push_str("    mov x3, #0\n");
    text.push_str("1:\n");
    text.push_str("    cmp x3, x1\n");
    text.push_str("    b.hs yev_pf_increment_overflow\n");
    text.push_str("    add x4, x0, x3\n");
    text.push_str("    ldrb w5, [x4]\n");
    text.push_str("    cmp x5, #57\n");
    text.push_str("    b.ne 2f\n");
    text.push_str("    mov x5, #48\n");
    text.push_str("    strb w5, [x4]\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("    b 1b\n");
    text.push_str("2:\n");
    text.push_str("    add x5, x5, #1\n");
    text.push_str("    strb w5, [x4]\n");
    text.push_str("    mov x0, x1\n");
    text.push_str("    mov x1, #0\n");
    text.push_str("    ret\n");
    // Every digit was a nine: the string becomes one followed by zeros, and because the digits are
    // least significant first the one goes at the top index, not at the first byte.
    text.push_str("yev_pf_increment_overflow:\n");
    text.push_str("    mov x3, #0\n");
    text.push_str("    sub x7, x1, #1\n");
    text.push_str("3:\n");
    text.push_str("    cmp x3, x7\n");
    text.push_str("    b.hs 4f\n");
    text.push_str("    add x4, x0, x3\n");
    text.push_str("    mov x6, #48\n");
    text.push_str("    strb w6, [x4]\n");
    text.push_str("    add x3, x3, #1\n");
    text.push_str("    b 3b\n");
    text.push_str("4:\n");
    text.push_str("    add x4, x0, x7\n");
    text.push_str("    mov x6, #49\n");
    text.push_str("    strb w6, [x4]\n");
    text.push_str("    mov x0, x1\n");
    text.push_str("    mov x1, #1\n");
    text.push_str("    ret\n");
    text
}

/// `yev_pf_inside`: whether the decimal at `x0` (length `x1`, point `x2`) lies between the two
/// midpoints, answering 1 when it does and 0 when it does not.
///
/// The midpoints and the flag are read from `float_state`'s words rather than passed: this routine
/// calls `yev_pf_compare` twice, so everything it needs between the calls has to be in memory, and
/// the words are the same ones the search reads.
pub fn float_inside() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_inside:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    str x1, [sp, #16]\n");
    text.push_str("    str x2, [sp, #24]\n");
    text.push_str("    adr x3, yev_pf_low\n");
    text.push_str("    adr x4, yev_pf_low_len\n");
    text.push_str("    ldr x4, [x4]\n");
    text.push_str("    adr x5, yev_pf_low_point\n");
    text.push_str("    ldr x5, [x5]\n");
    text.push_str("    bl yev_pf_compare\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.gt 1f\n");
    text.push_str("    b.lt yev_pf_inside_no\n");
    text.push_str("    adr x6, yev_pf_inclusive\n");
    text.push_str("    ldr x6, [x6]\n");
    text.push_str("    cbz x6, yev_pf_inside_no\n");
    text.push_str("1:\n");
    text.push_str("    ldr x0, [sp, #8]\n");
    text.push_str("    ldr x1, [sp, #16]\n");
    text.push_str("    ldr x2, [sp, #24]\n");
    text.push_str("    adr x3, yev_pf_high\n");
    text.push_str("    adr x4, yev_pf_high_len\n");
    text.push_str("    ldr x4, [x4]\n");
    text.push_str("    adr x5, yev_pf_high_point\n");
    text.push_str("    ldr x5, [x5]\n");
    text.push_str("    bl yev_pf_compare\n");
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.lt yev_pf_inside_yes\n");
    text.push_str("    b.gt yev_pf_inside_no\n");
    text.push_str("    adr x6, yev_pf_inclusive\n");
    text.push_str("    ldr x6, [x6]\n");
    text.push_str("    cbz x6, yev_pf_inside_no\n");
    text.push_str("yev_pf_inside_yes:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text.push_str("yev_pf_inside_no:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text
}

/// `yev_pf_shortest`: the shortest decimal inside the interval, answering `x0` = the digits,
/// `x1` = their length, `x2` = the point.
///
/// The search is `compiler/src/float_text.rs`'s: for each length from one to seventeen, the value's
/// first `count` digits are the floor and one more than them is the ceiling; whichever of the two
/// lies inside the interval is a candidate, and when both do the digit that was cut decides, five or
/// more going up. The digits are stored least significant first, so the first `count` digits of the
/// value are the top `count` of the array - index `length - count + j` - and a position past the end
/// is a zero.
pub fn float_shortest() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_shortest:\n");
    text.push_str("    sub sp, sp, #64\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    mov x9, #1\n");
    text.push_str("    str x9, [sp, #8]\n");
    // One length at a time.
    text.push_str("yev_pf_shortest_count:\n");
    text.push_str("    ldr x9, [sp, #8]\n");
    text.push_str("    mov x10, #17\n");
    text.push_str("    cmp x9, x10\n");
    text.push_str("    b.hi yev_pf_shortest_last\n");
    // The floor: `count` digits of the value from the top, zero past its length.
    text.push_str("    adr x11, yev_pf_floor\n");
    text.push_str("    adr x12, yev_pf_exact\n");
    text.push_str("    adr x13, yev_pf_exact_len\n");
    text.push_str("    ldr x13, [x13]\n");
    text.push_str("    mov x14, #0\n");
    text.push_str("yev_pf_shortest_fill:\n");
    text.push_str("    cmp x14, x9\n");
    text.push_str("    b.hs yev_pf_shortest_filled\n");
    // source index = length - count + j
    text.push_str("    sub x15, x13, x9\n");
    text.push_str("    add x15, x15, x14\n");
    text.push_str("    mov x16, #48\n");
    text.push_str("    cmp x15, #0\n");
    text.push_str("    b.lt 1f\n");
    text.push_str("    cmp x15, x13\n");
    text.push_str("    b.hs 1f\n");
    text.push_str("    add x17, x12, x15\n");
    text.push_str("    ldrb w16, [x17]\n");
    text.push_str("1:\n");
    text.push_str("    add x17, x11, x14\n");
    text.push_str("    strb w16, [x17]\n");
    text.push_str("    add x14, x14, #1\n");
    text.push_str("    b yev_pf_shortest_fill\n");
    text.push_str("yev_pf_shortest_filled:\n");
    // The ceiling is the floor plus one, in a buffer of its own.
    text.push_str("    adr x0, yev_pf_ceiling\n");
    text.push_str("    mov x1, #0\n");
    text.push_str("2:\n");
    text.push_str("    cmp x1, x9\n");
    text.push_str("    b.hs 3f\n");
    text.push_str("    add x2, x11, x1\n");
    text.push_str("    ldrb w3, [x2]\n");
    text.push_str("    add x4, x0, x1\n");
    text.push_str("    strb w3, [x4]\n");
    text.push_str("    add x1, x1, #1\n");
    text.push_str("    b 2b\n");
    text.push_str("3:\n");
    text.push_str("    mov x1, x9\n");
    text.push_str("    bl yev_pf_increment\n");
    text.push_str("    str x1, [sp, #16]\n");
    // Is the floor inside?
    text.push_str("    adr x0, yev_pf_floor\n");
    text.push_str("    mov x1, x9\n");
    text.push_str("    adr x2, yev_pf_exact_point\n");
    text.push_str("    ldr x2, [x2]\n");
    text.push_str("    bl yev_pf_inside\n");
    text.push_str("    str x0, [sp, #24]\n");
    // Is the ceiling inside? Its point is the exact point plus what the carry added.
    text.push_str("    adr x0, yev_pf_ceiling\n");
    text.push_str("    ldr x1, [sp, #8]\n");
    text.push_str("    adr x2, yev_pf_exact_point\n");
    text.push_str("    ldr x2, [x2]\n");
    text.push_str("    ldr x3, [sp, #16]\n");
    text.push_str("    add x2, x2, x3\n");
    text.push_str("    bl yev_pf_inside\n");
    text.push_str("    str x0, [sp, #32]\n");
    // Both, one, or neither.
    text.push_str("    ldr x9, [sp, #24]\n");
    text.push_str("    ldr x10, [sp, #32]\n");
    text.push_str("    cmp x9, #0\n");
    text.push_str("    b.eq yev_pf_shortest_only_ceiling\n");
    text.push_str("    cmp x10, #0\n");
    text.push_str("    b.eq yev_pf_shortest_take_floor\n");
    // Both: the digit that was cut decides.
    text.push_str("    ldr x11, [sp, #8]\n");
    text.push_str("    adr x12, yev_pf_exact\n");
    text.push_str("    adr x13, yev_pf_exact_len\n");
    text.push_str("    ldr x13, [x13]\n");
    text.push_str("    sub x15, x13, x11\n");
    text.push_str("    sub x15, x15, #1\n");
    text.push_str("    mov x16, #48\n");
    text.push_str("    cmp x15, #0\n");
    text.push_str("    b.lt 4f\n");
    text.push_str("    cmp x15, x13\n");
    text.push_str("    b.hs 4f\n");
    text.push_str("    add x17, x12, x15\n");
    text.push_str("    ldrb w16, [x17]\n");
    text.push_str("4:\n");
    text.push_str("    cmp x16, #53\n");
    text.push_str("    b.hs yev_pf_shortest_take_ceiling\n");
    text.push_str("    b yev_pf_shortest_take_floor\n");
    text.push_str("yev_pf_shortest_only_ceiling:\n");
    text.push_str("    cmp x10, #0\n");
    text.push_str("    b.ne yev_pf_shortest_take_ceiling\n");
    // Neither: one more digit.
    text.push_str("    ldr x9, [sp, #8]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    str x9, [sp, #8]\n");
    text.push_str("    b yev_pf_shortest_count\n");
    text.push_str("yev_pf_shortest_take_floor:\n");
    text.push_str("    adr x0, yev_pf_floor\n");
    text.push_str("    ldr x1, [sp, #8]\n");
    text.push_str("    adr x2, yev_pf_exact_point\n");
    text.push_str("    ldr x2, [x2]\n");
    text.push_str("    b yev_pf_shortest_done\n");
    text.push_str("yev_pf_shortest_take_ceiling:\n");
    text.push_str("    adr x0, yev_pf_ceiling\n");
    text.push_str("    ldr x1, [sp, #8]\n");
    text.push_str("    adr x2, yev_pf_exact_point\n");
    text.push_str("    ldr x2, [x2]\n");
    text.push_str("    ldr x3, [sp, #16]\n");
    text.push_str("    add x2, x2, x3\n");
    text.push_str("    b yev_pf_shortest_done\n");
    // Seventeen digits and no shorter answer: the value truncated to seventeen.
    text.push_str("yev_pf_shortest_last:\n");
    text.push_str("    mov x9, #17\n");
    text.push_str("    str x9, [sp, #8]\n");
    text.push_str("    adr x11, yev_pf_floor\n");
    text.push_str("    adr x12, yev_pf_exact\n");
    text.push_str("    adr x13, yev_pf_exact_len\n");
    text.push_str("    ldr x13, [x13]\n");
    text.push_str("    mov x14, #0\n");
    text.push_str("5:\n");
    text.push_str("    cmp x14, x9\n");
    text.push_str("    b.hs 6f\n");
    text.push_str("    sub x15, x13, x9\n");
    text.push_str("    add x15, x15, x14\n");
    text.push_str("    mov x16, #48\n");
    text.push_str("    cmp x15, #0\n");
    text.push_str("    b.lt 7f\n");
    text.push_str("    cmp x15, x13\n");
    text.push_str("    b.hs 7f\n");
    text.push_str("    add x17, x12, x15\n");
    text.push_str("    ldrb w16, [x17]\n");
    text.push_str("7:\n");
    text.push_str("    add x17, x11, x14\n");
    text.push_str("    strb w16, [x17]\n");
    text.push_str("    add x14, x14, #1\n");
    text.push_str("    b 5b\n");
    text.push_str("6:\n");
    text.push_str("    adr x0, yev_pf_floor\n");
    text.push_str("    mov x1, #17\n");
    text.push_str("    adr x2, yev_pf_exact_point\n");
    text.push_str("    ldr x2, [x2]\n");
    text.push_str("yev_pf_shortest_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #64\n");
    text.push_str("    ret\n");
    text
}

/// `yev_float_text`: the decimal text `print` writes for a float, answering `x0` = `yev_pf_out`
/// and `x1` = its length.
///
/// The bits are split the way IEEE 754 splits them: a sign, an eleven-bit exponent and a fifty-two
/// bit mantissa, the mantissa carrying an implicit leading one unless the exponent field is zero, in
/// which case the value is the mantissa alone scaled by `2^-1074`. Zero has its own answer, `0`,
/// because expanding it would say the same thing at length and the reference does not write `0.0`.
///
/// The interval the shortest decimal is searched in comes from the neighbour above and the
/// neighbour below: `2m-1` and `2m+1` at `e-1`, except at the bottom of a binade above the smallest
/// one, where the neighbour below is half as far away, so the low end widens to `4m-1` at `e-2`.
/// `inclusive` records whether the interval is closed, which it is exactly when `m` is even.
///
/// The frame holds the bits, the sign, the exponent field, the mantissa, `m`, `e` and the sign
/// again for after the search, because every routine called here clobbers the registers.
pub fn float_text() -> String {
    let mut text = String::new();
    text.push_str("yev_float_text:\n");
    text.push_str("    sub sp, sp, #96\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    // The sign is the integer's own sign, and the magnitude is the bits with the sign removed: this
    // assembler has no shift and no mask, so the split is a comparison and a subtraction rather than
    // the `lsr` and `and` the bits invite.
    text.push_str("    cmp x0, #0\n");
    text.push_str("    b.mi yev_float_text_negative\n");
    text.push_str("    mov x12, #0\n");
    text.push_str("    b yev_float_text_signed\n");
    text.push_str("yev_float_text_negative:\n");
    text.push_str("    mov x12, #1\n");
    text.push_str(&format!("    {}\n", mov_wide("x9", (1u64 << 63) as usize)));
    text.push_str("    sub x0, x0, x9\n");
    text.push_str("yev_float_text_signed:\n");
    text.push_str("    str x12, [sp, #24]\n");
    text.push_str("    str x0, [sp, #64]\n");
    text.push_str("    cbz x0, yev_float_text_zero\n");
    // The exponent field is the magnitude divided by 2^52, which is exact; the mantissa is what is
    // left over. A division that keeps the remainder is the only way to take a field apart without a
    // shift.
    text.push_str(&format!("    {}\n", mov_wide("x9", (1u64 << 52) as usize)));
    text.push_str("    str x9, [sp, #72]\n");
    text.push_str("    udiv x13, x0, x9\n");
    text.push_str("    str x13, [sp, #32]\n");
    text.push_str("    mul x10, x13, x9\n");
    text.push_str("    sub x15, x0, x10\n");
    text.push_str("    str x15, [sp, #40]\n");
    text.push_str("    cbnz x13, yev_float_text_normal\n");
    text.push_str("    mov x16, x15\n");
    text.push_str("    mov x17, #1074\n");
    text.push_str("    neg x17, x17\n");
    text.push_str("    b yev_float_text_scaled\n");
    text.push_str("yev_float_text_normal:\n");
    text.push_str("    ldr x9, [sp, #72]\n");
    text.push_str("    add x16, x15, x9\n");
    text.push_str("    sub x17, x13, #1075\n");
    text.push_str("yev_float_text_scaled:\n");
    text.push_str("    str x16, [sp, #48]\n");
    text.push_str("    str x17, [sp, #56]\n");
    // the exact decimal, which the search starts from
    text.push_str("    adr x0, yev_pf_exact\n");
    text.push_str("    mov x1, x16\n");
    text.push_str("    mov x2, x17\n");
    text.push_str("    bl yev_pf_expand\n");
    text.push_str("    adr x9, yev_pf_exact_len\n");
    text.push_str("    str x0, [x9]\n");
    text.push_str("    adr x9, yev_pf_exact_point\n");
    text.push_str("    str x1, [x9]\n");
    // inclusive exactly when the mantissa is even, and parity without a mask is the remainder of a
    // division by two
    text.push_str("    ldr x16, [sp, #48]\n");
    text.push_str("    mov x11, #2\n");
    text.push_str("    udiv x9, x16, x11\n");
    text.push_str("    msub x9, x9, x11, x16\n");
    text.push_str("    cbz x9, yev_float_text_even\n");
    text.push_str("    mov x9, #0\n");
    text.push_str("    b yev_float_text_parity\n");
    text.push_str("yev_float_text_even:\n");
    text.push_str("    mov x9, #1\n");
    text.push_str("yev_float_text_parity:\n");
    text.push_str("    adr x10, yev_pf_inclusive\n");
    text.push_str("    str x9, [x10]\n");
    // the widening at the bottom of a binade above the smallest
    text.push_str("    ldr x15, [sp, #40]\n");
    text.push_str("    ldr x13, [sp, #32]\n");
    text.push_str("    cbnz x15, yev_float_text_narrow\n");
    text.push_str("    cmp x13, #1\n");
    text.push_str("    b.le yev_float_text_narrow\n");
    // low = 4m-1 at e-2
    text.push_str("    ldr x16, [sp, #48]\n");
    text.push_str("    add x20, x16, x16\n");
    text.push_str("    add x20, x20, x20\n");
    text.push_str("    sub x20, x20, #1\n");
    text.push_str("    ldr x17, [sp, #56]\n");
    text.push_str("    sub x21, x17, #2\n");
    text.push_str("    adr x0, yev_pf_low\n");
    text.push_str("    mov x1, x20\n");
    text.push_str("    mov x2, x21\n");
    text.push_str("    bl yev_pf_expand\n");
    text.push_str("    adr x9, yev_pf_low_len\n");
    text.push_str("    str x0, [x9]\n");
    text.push_str("    adr x9, yev_pf_low_point\n");
    text.push_str("    str x1, [x9]\n");
    // high = 2m+1 at e-1
    text.push_str("    ldr x16, [sp, #48]\n");
    text.push_str("    add x20, x16, x16\n");
    text.push_str("    add x20, x20, #1\n");
    text.push_str("    ldr x17, [sp, #56]\n");
    text.push_str("    sub x21, x17, #1\n");
    text.push_str("    adr x0, yev_pf_high\n");
    text.push_str("    mov x1, x20\n");
    text.push_str("    mov x2, x21\n");
    text.push_str("    bl yev_pf_expand\n");
    text.push_str("    adr x9, yev_pf_high_len\n");
    text.push_str("    str x0, [x9]\n");
    text.push_str("    adr x9, yev_pf_high_point\n");
    text.push_str("    str x1, [x9]\n");
    text.push_str("    b yev_float_text_search\n");
    text.push_str("yev_float_text_narrow:\n");
    text.push_str("    ldr x16, [sp, #48]\n");
    text.push_str("    add x20, x16, x16\n");
    text.push_str("    sub x20, x20, #1\n");
    text.push_str("    ldr x17, [sp, #56]\n");
    text.push_str("    sub x21, x17, #1\n");
    text.push_str("    adr x0, yev_pf_low\n");
    text.push_str("    mov x1, x20\n");
    text.push_str("    mov x2, x21\n");
    text.push_str("    bl yev_pf_expand\n");
    text.push_str("    adr x9, yev_pf_low_len\n");
    text.push_str("    str x0, [x9]\n");
    text.push_str("    adr x9, yev_pf_low_point\n");
    text.push_str("    str x1, [x9]\n");
    text.push_str("    ldr x16, [sp, #48]\n");
    text.push_str("    add x20, x16, x16\n");
    text.push_str("    add x20, x20, #1\n");
    text.push_str("    ldr x17, [sp, #56]\n");
    text.push_str("    sub x21, x17, #1\n");
    text.push_str("    adr x0, yev_pf_high\n");
    text.push_str("    mov x1, x20\n");
    text.push_str("    mov x2, x21\n");
    text.push_str("    bl yev_pf_expand\n");
    text.push_str("    adr x9, yev_pf_high_len\n");
    text.push_str("    str x0, [x9]\n");
    text.push_str("    adr x9, yev_pf_high_point\n");
    text.push_str("    str x1, [x9]\n");
    text.push_str("yev_float_text_search:\n");
    text.push_str("    bl yev_pf_shortest\n");
    text.push_str("    mov x9, x0\n");
    text.push_str("    mov x10, x1\n");
    text.push_str("    mov x11, x2\n");
    text.push_str("    ldr x0, [sp, #24]\n");
    text.push_str("    mov x1, x9\n");
    text.push_str("    mov x2, x10\n");
    text.push_str("    mov x3, x11\n");
    text.push_str("    bl yev_pf_render\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #96\n");
    text.push_str("    ret\n");
    text.push_str("yev_float_text_zero:\n");
    text.push_str("    adr x0, yev_pf_out\n");
    text.push_str("    mov x9, #48\n");
    text.push_str("    strb w9, [x0]\n");
    text.push_str("    mov x1, #1\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #96\n");
    text.push_str("    ret\n");
    text
}

/// `yev_pf_render`: a sign, a digit string and a point as the text `print` writes, answering
/// `x0` = `yev_pf_out` and `x1` = its length.
///
/// The three cases are `compiler/src/float_text.rs`'s: a point at or below zero is `0.` and the
/// zeros the point names before the digits, a point at or past the length is the digits and the zeros
/// after them, and anything between is the digits either side of a `.`. The digits are stored least
/// significant first, so writing them means walking the array backwards, and an integral value never
/// gets a trailing `.0` because the second case writes no point at all.
pub fn float_render() -> String {
    let mut text = String::new();
    text.push_str("yev_pf_render:\n");
    text.push_str("    adr x9, yev_pf_out\n");
    text.push_str("    mov x10, x9\n");
    text.push_str("    cbz x0, yev_pf_render_unsigned\n");
    text.push_str("    mov x11, #45\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("yev_pf_render_unsigned:\n");
    text.push_str("    cmp x3, #0\n");
    text.push_str("    b.gt yev_pf_render_positive\n");
    // 0. then -point zeros then the digits
    text.push_str("    mov x11, #48\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    mov x11, #46\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    neg x12, x3\n");
    text.push_str("    mov x13, #0\n");
    text.push_str("yev_pf_render_zeros:\n");
    text.push_str("    cmp x13, x12\n");
    text.push_str("    b.hs yev_pf_render_digits\n");
    text.push_str("    mov x11, #48\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    add x13, x13, #1\n");
    text.push_str("    b yev_pf_render_zeros\n");
    // the digits, most significant first
    text.push_str("yev_pf_render_digits:\n");
    text.push_str("    mov x13, x2\n");
    text.push_str("yev_pf_render_digit_loop:\n");
    text.push_str("    cbz x13, yev_pf_render_done\n");
    text.push_str("    sub x13, x13, #1\n");
    text.push_str("    add x14, x1, x13\n");
    text.push_str("    ldrb w11, [x14]\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    b yev_pf_render_digit_loop\n");
    // the point is at or past the length: digits then trailing zeros
    text.push_str("yev_pf_render_positive:\n");
    text.push_str("    cmp x3, x2\n");
    text.push_str("    b.lo yev_pf_render_split\n");
    text.push_str("    mov x13, x2\n");
    text.push_str("yev_pf_render_whole:\n");
    text.push_str("    cbz x13, yev_pf_render_trailing\n");
    text.push_str("    sub x13, x13, #1\n");
    text.push_str("    add x14, x1, x13\n");
    text.push_str("    ldrb w11, [x14]\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    b yev_pf_render_whole\n");
    text.push_str("yev_pf_render_trailing:\n");
    text.push_str("    sub x12, x3, x2\n");
    text.push_str("    mov x13, #0\n");
    text.push_str("yev_pf_render_trailing_loop:\n");
    text.push_str("    cmp x13, x12\n");
    text.push_str("    b.hs yev_pf_render_done\n");
    text.push_str("    mov x11, #48\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    add x13, x13, #1\n");
    text.push_str("    b yev_pf_render_trailing_loop\n");
    // a point inside the digits: the top part, a dot, the rest
    // A point inside the digits: `point` digits come before it and the rest after, so the top loop
    // writes down to the index `length - point` and the bottom loop from the index before that.
    // Measured wrong before this: the top loop stopped at the point itself, which wrote the digits
    // after it on the wrong side and turned `2.25` into `22.5`.
    text.push_str("yev_pf_render_split:\n");
    text.push_str("    sub x12, x2, x3\n");
    text.push_str("    mov x13, x2\n");
    text.push_str("yev_pf_render_top:\n");
    text.push_str("    cmp x13, x12\n");
    text.push_str("    b.ls yev_pf_render_point\n");
    text.push_str("    sub x13, x13, #1\n");
    text.push_str("    add x14, x1, x13\n");
    text.push_str("    ldrb w11, [x14]\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    b yev_pf_render_top\n");
    text.push_str("yev_pf_render_point:\n");
    text.push_str("    mov x11, #46\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    mov x13, x12\n");
    text.push_str("yev_pf_render_bottom:\n");
    text.push_str("    cbz x13, yev_pf_render_done\n");
    text.push_str("    sub x13, x13, #1\n");
    text.push_str("    add x14, x1, x13\n");
    text.push_str("    ldrb w11, [x14]\n");
    text.push_str("    strb w11, [x9]\n");
    text.push_str("    add x9, x9, #1\n");
    text.push_str("    b yev_pf_render_bottom\n");
    text.push_str("yev_pf_render_done:\n");
    text.push_str("    mov x0, x10\n");
    text.push_str("    sub x1, x9, x10\n");
    text.push_str("    ret\n");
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
/// One string in the code's own section, padded to a whole number of words.
///
/// An instruction after a sentence whose length is not a multiple of four lands off its boundary, and
/// the linker refuses the branch that reaches it: `runtime_strings` already pads the four sentences it
/// puts beside code, and every string here is beside code too - `task_report` and the drain are
/// emitted after them - so every one of these is padded the same way. The padding is zero bytes and
/// nothing writes them: the length each write is given is the sentence's own.
fn padded_ascii(label: &str, sentence: &str) -> String {
    let pad = (4 - sentence.len() % 4) % 4;
    let padded = format!("{}{}", sentence, "\0".repeat(pad));
    format!(
        "{label}:\n    .ascii {}\n",
        crate::yma::ascii_literal(&padded)
    )
}

/// The strings the opener, the reader and the stops refer to.
pub fn opener_strings() -> String {
    let mut text = String::new();
    text.push_str(&padded_ascii(
        "yev_cannot_open",
        crate::native::CANNOT_OPEN_HEAD,
    ));
    text.push_str(&padded_ascii("yev_open_colon", "`: "));
    text.push_str(&padded_ascii(
        "yev_path_too_long",
        "the path is longer than the heap has left\n",
    ));
    text.push_str(&padded_ascii("yev_cannot_read", "cannot read: "));
    // The sentence the other two back ends print for YEV5034, from the same constant they print it
    // from: a run that reads too large a file says the same words on every target, and the number
    // after it is this target's limit.
    text.push_str(&padded_ascii(
        "yev_read_limit_sentence",
        crate::native::FILE_SIZE,
    ));
    // The end of the arena, in the x86-64 back end's words and with its code: the two targets stop
    // the same run with the same sentence, and this one says nothing of its own about a heap.
    text.push_str(&padded_ascii("yev_memory", crate::native::MEMORY));
    text.push_str(&padded_ascii("yev_memory_of", crate::native::MEMORY_OF));
    text.push_str(&padded_ascii("yev_memory_size", &HEAP_BYTES.to_string()));
    text.push_str(&padded_ascii("yev_memory_newline", "\n"));
    // The room a run has for waiting tasks, and the spawn it refused, in the x86-64 back end's own
    // words: the two targets stop the same run with the same sentence.
    text.push_str(&padded_ascii(
        "yev_task_room_message",
        crate::native::TASK_ROOM,
    ));
    text.push_str(&padded_ascii(
        "yev_task_room_spawn",
        crate::native::TASK_ROOM_SPAWN,
    ));
    text.push_str(&padded_ascii(
        "yev_task_room_close",
        crate::native::TASK_ROOM_CLOSE,
    ));
    text.push_str(&padded_ascii("yev_line_end", "\n"));
    // The sentence the x86 back end writes when a descriptor cannot be written through, from the
    // same words, so a stop on either path reads the same.
    text.push_str(&padded_ascii(
        "yev_cannot_write_head",
        crate::native::CANNOT_WRITE_HEAD,
    ));
    // The sentence a byte outside 0 to 255 stops with, from the x86-64 back end's own words and
    // with its code: a stop on either path reads the same, and the number between the two parts is
    // the value the run actually had.
    text.push_str(&padded_ascii(
        "yev_byte_range_head",
        crate::native::BYTE_RANGE_HEAD,
    ));
    text.push_str(&padded_ascii(
        "yev_byte_range_tail",
        crate::native::BYTE_RANGE_TAIL,
    ));
    // The sentence the interpreter raises for a write to a descriptor opened for reading, in two
    // parts around the path, and the sentence a program stops with when it would hold more files
    // open than the tables have room to name.
    text.push_str(&padded_ascii("yev_no_place", crate::native::NO_TABLE_ROOM));
    text.push_str(&padded_ascii(
        "yev_read_only_head",
        crate::native::READ_ONLY_HEAD,
    ));
    text.push_str(&padded_ascii(
        "yev_read_only_tail",
        crate::native::READ_ONLY_TAIL,
    ));
    text.push_str(&padded_ascii("yev_errno_open", " (os error "));
    text.push_str(&padded_ascii("yev_errno_close", ")\n"));
    text.push_str(&padded_ascii("yev_cause_unknown", "Unknown error "));
    for (number, cause) in crate::native::ERRNO_CAUSES {
        text.push_str(&padded_ascii(&format!("yev_cause_{number}"), cause));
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
    // The task queue's own storage, in the same section and for the same reason: `.space` in `.data`
    // is bytes in the file, and these are tables a run fills rather than values it starts with.
    //
    // Five tables and a word. `yev_task` is the identity of the task the run is in, 0 being the
    // program itself; `yev_task_head` and `yev_task_tail` are the queue's ends; and the three tables
    // hold, per identity, which function to run, whether it has finished, and the task that spawned
    // it. Each is `TASKS + 1` entries so that an identity is never 0 and one number indexes all
    // three, and the sizes are written from `TASKS` rather than repeated.
    text.push_str("yev_task:\n    .space 8\n");
    text.push_str("yev_task_head:\n    .space 8\n");
    text.push_str("yev_task_tail:\n    .space 8\n");
    for table in ["yev_task_site", "yev_task_done", "yev_task_parent"] {
        text.push_str(&format!(
            "{table}:\n    .space {}\n",
            8 * (crate::native::TASKS + 1)
        ));
    }
    // Where `write_bytes` gathers the bytes of one run before writing them, for the same reason as
    // the read scratch: it is written, so it is `.bss`, and it is a fixed run so a list longer than
    // it goes out in runs rather than being held beside itself. It sits after the queue's tables and
    // after the bump pointer, so no padding is added between the region's start and the pointer.
    // The path each descriptor was opened with, and the descriptor the last write call was made
    // with: 256 descriptors is what the x86-64 back end reserves for the same two tables.
    text.push_str("yev_open_paths:\n    .space 2048\nyev_open_lengths:\n    .space 2048\n");
    text.push_str("yev_open_modes:\n    .space 2048\n");
    text.push_str("yev_write_fd:\n    .space 8\n");
    text.push_str("yev_write_scratch:\n");
    text.push_str(&format!("    .space {}\n", crate::native::WRITE_CHUNK));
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

/// One piece of a stop's sentence: the descriptor in `x0`, the label in `x1`, the length in `x2`.
///
/// The pieces are the interpreter's words character for character, and the numbers between them are
/// written by the integer routine, so a stop on this target reads the way the interpreter's does.
fn piece(text: &mut String, label: &str, length: usize) {
    text.push_str(&format!(
        "    adr x1, {label}\n    mov x2, #{length}\n    mov x0, #2\n    bl yev_write\n"
    ));
}

/// `yev_int_text`: the integer in `x0`, answered as a text of its decimal digits, whose length sits
/// in the eight bytes in front of its bytes (part 16 §16.5). The digits are built backwards on the
/// stack - the remainder of a division by ten is the last one - and then copied into a block of the
/// allocator's, because a text is a value and its bytes have to outlive this frame.
///
/// The allocator writes `x0` and `x9` to `x13`, so the digit pointer and the length are kept on the
/// stack across the call rather than in registers: the contract above `allocator` says which
/// registers survive, and this is the third routine to rely on it.
pub fn int_text() -> String {
    let mut text = String::new();
    text.push_str("yev_int_text:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    mov x9, x0\n");
    text.push_str("    mov x10, #0\n");
    text.push_str("    cmp x9, #0\n");
    text.push_str("    b.ge yev_int_text_digits\n");
    text.push_str("    mov x10, #1\n");
    text.push_str("    neg x9, x9\n");
    text.push_str("yev_int_text_digits:\n");
    // One past the last byte of the buffer, which is the top of this frame's digits: a sixty-four
    // bit integer is at most nineteen digits and a sign, and the buffer is twenty-four bytes.
    text.push_str("    add x11, sp, #47\n");
    text.push_str("    mov x12, x9\n");
    text.push_str("    mov x13, #10\n");
    text.push_str("yev_int_text_loop:\n");
    text.push_str("    udiv x14, x12, x13\n");
    text.push_str("    msub x15, x14, x13, x12\n");
    text.push_str("    add x15, x15, #48\n");
    text.push_str("    sub x11, x11, #1\n");
    text.push_str("    strb w15, [x11]\n");
    text.push_str("    mov x12, x14\n");
    text.push_str("    cbnz x12, yev_int_text_loop\n");
    text.push_str("    cbz x10, yev_int_text_built\n");
    text.push_str("    sub x11, x11, #1\n");
    text.push_str("    mov x15, #45\n");
    text.push_str("    strb w15, [x11]\n");
    text.push_str("yev_int_text_built:\n");
    text.push_str("    add x14, sp, #47\n");
    text.push_str("    sub x14, x14, x11\n");
    text.push_str("    str x11, [sp, #8]\n");
    text.push_str("    str x14, [sp, #16]\n");
    text.push_str("    mov x0, x14\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    ldr x14, [sp, #16]\n");
    text.push_str("    str x14, [x9]\n");
    text.push_str("    ldr x11, [sp, #8]\n");
    text.push_str("    mov x12, #0\n");
    text.push_str("yev_int_text_copy:\n");
    text.push_str("    cmp x12, x14\n");
    text.push_str("    b.hs yev_int_text_copied\n");
    text.push_str("    add x13, x11, x12\n");
    text.push_str("    ldrb w15, [x13]\n");
    text.push_str("    add x13, x0, x12\n");
    text.push_str("    strb w15, [x13]\n");
    text.push_str("    add x12, x12, #1\n");
    text.push_str("    b yev_int_text_copy\n");
    text.push_str("yev_int_text_copied:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text
}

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
    // The descriptor this call was made with, kept where the failure can read it: the failure path
    // has the negative errno in `x0` and nothing else, and a sentence that cannot name the file is
    // the defect this routine exists to stop making.
    text.push_str("    adr x9, yev_write_fd\n");
    text.push_str("    str x0, [x9]\n");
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
    // The sentence the interpreter raises, in its three parts: the code and the opening words, the
    // file's path, then the colon and the host's word for the number. `x19` and `x20` are clobbered
    // without saving them because this path does not return - it exits - and `yev_write_errno`
    // leaves the number where the caller put it.
    text.push_str("yev_write_failed:\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    neg x19, x19\n");
    text.push_str("    adr x9, yev_write_fd\n");
    text.push_str("    ldr x20, [x9]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_cannot_write_head\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::CANNOT_WRITE_HEAD.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x10, #8\n");
    text.push_str("    mul x11, x20, x10\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x9, yev_open_paths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x1, [x9]\n");
    text.push_str("    adr x9, yev_open_lengths\n");
    text.push_str("    add x9, x9, x11\n");
    text.push_str("    ldr x2, [x9]\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_open_colon\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::OPEN_CAUSE.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, x19\n");
    text.push_str("    bl yev_write_errno\n");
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
    // `yev_text_slice_range` and `yev_text_slice_cut`: the two stops a `text_slice` that cannot be
    // taken ends in. The first takes the text's length in `x0`, the first bound in `x1` and the
    // second in `x2`; the second takes the first bound in `x0` and the second in `x1`. Both write the
    // interpreter's sentence with the numbers this run actually had and exit 1, so a stop reads the
    // same on either path.
    text.push_str("yev_text_slice_range:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    str x1, [sp, #16]\n");
    text.push_str("    str x2, [sp, #24]\n");
    piece(
        &mut text,
        "yev_text_slice_head",
        crate::native::TEXT_SLICE_HEAD.len(),
    );
    text.push_str("    ldr x0, [sp, #8]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_slice_long",
        crate::native::TEXT_SLICE_LONG.len(),
    );
    text.push_str("    ldr x0, [sp, #16]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_slice_to",
        crate::native::TEXT_SLICE_TO.len(),
    );
    text.push_str("    ldr x0, [sp, #24]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_slice_not_one",
        crate::native::TEXT_SLICE_NOT_ONE.len(),
    );
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str(&format!(
        "    mov x0, #1\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
    // `yev_subsequence_fault`: the stop a range the list does not have ends in. The length arrives
    // in `x0`, the first bound in `x1` and the second in `x2`, and the sentence is the interpreter's
    // with the three numbers this run had (part 16 §16.5).
    text.push_str("yev_subsequence_fault:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    str x1, [sp, #16]\n");
    text.push_str("    str x2, [sp, #24]\n");
    piece(
        &mut text,
        "yev_subsequence_head",
        crate::native::SUBSEQUENCE_HEAD.len(),
    );
    text.push_str("    ldr x0, [sp, #8]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_subsequence_middle",
        crate::native::SUBSEQUENCE_MIDDLE.len(),
    );
    text.push_str("    ldr x0, [sp, #16]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_subsequence_between",
        crate::native::SUBSEQUENCE_BETWEEN.len(),
    );
    text.push_str("    ldr x0, [sp, #24]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_subsequence_tail",
        crate::native::SUBSEQUENCE_TAIL.len(),
    );
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str(&format!(
        "    mov x0, #1\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
    // `yev_text_byte_fault`: the stop a `text_byte` ends in when the position is outside the text.
    // The length arrives in `x0` and the position in `x1`, and the sentence is the interpreter's,
    // with the two numbers this run actually had (part 16 §16.5).
    text.push_str("yev_text_byte_fault:\n");
    text.push_str("    sub sp, sp, #32\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    str x1, [sp, #16]\n");
    piece(
        &mut text,
        "yev_text_byte_head",
        crate::native::TEXT_BYTE_HEAD.len(),
    );
    text.push_str("    ldr x0, [sp, #8]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_byte_middle",
        crate::native::TEXT_BYTE_MIDDLE.len(),
    );
    text.push_str("    ldr x0, [sp, #16]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_byte_tail",
        crate::native::TEXT_BYTE_TAIL.len(),
    );
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #32\n");
    text.push_str(&format!(
        "    mov x0, #1\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
    text.push_str("yev_text_slice_cut:\n");
    text.push_str("    sub sp, sp, #32\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x0, [sp, #8]\n");
    text.push_str("    str x1, [sp, #16]\n");
    piece(
        &mut text,
        "yev_text_slice_cut_head",
        crate::native::TEXT_SLICE_CUT_HEAD.len(),
    );
    text.push_str("    ldr x0, [sp, #8]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_slice_cut_and",
        crate::native::TEXT_SLICE_CUT_AND.len(),
    );
    text.push_str("    ldr x0, [sp, #16]\n    bl yev_print_i64_err\n");
    piece(
        &mut text,
        "yev_text_slice_cut_tail",
        crate::native::TEXT_SLICE_CUT_TAIL.len(),
    );
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #32\n");
    text.push_str(&format!(
        "    mov x0, #1\n    mov x8, #{}\n    svc #0\n",
        crate::aarch64::EXIT
    ));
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
    // `yev_print_list_i64`: a list of `Int64` written the way the interpreter writes one - the
    // values in order between brackets, separated by `", "` (`value.rs`, `to_display_string`).
    // The handle arrives in `x0`: the length at the handle, the values after it. The handle, the
    // index and the length live in `x19` to `x21`, which the callers of this routine keep, because
    // `yev_print_i64` and `yev_write` are free to use the registers below them.
    text.push_str("yev_print_list_i64:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    // The index in `x19`, the length in `x20`, and a pointer that walks the values in `x21`, so no
    // instruction here needs a shifted register: the assembler takes an address as a base and a
    // displacement, and a scaled index is neither.
    text.push_str("    mov x21, x0\n");
    text.push_str("    ldr x20, [x0]\n");
    text.push_str("    add x21, x21, #8\n");
    text.push_str("    mov x19, #0\n");
    text.push_str("    adr x1, yev_open_bracket\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("1:\n");
    text.push_str("    cmp x19, x20\n");
    text.push_str("    b.ge 3f\n");
    // The separator goes before every value but the first, which is what `join(", ")` writes.
    text.push_str("    cbz x19, 2f\n");
    text.push_str("    adr x1, yev_comma_space\n");
    text.push_str("    mov x2, #2\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("2:\n");
    text.push_str("    ldr x0, [x21]\n");
    text.push_str("    bl yev_print_i64\n");
    text.push_str("    add x21, x21, #8\n");
    text.push_str("    add x19, x19, #1\n");
    text.push_str("    b 1b\n");
    text.push_str("3:\n");
    text.push_str("    adr x1, yev_close_bracket\n");
    text.push_str("    mov x2, #1\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");

    // The stop every guarded integer operation reaches, in the interpreter's own sentence.
    // A float that leaves the range stops with the interpreter's `YEV4017` sentence, written in
    // its three pieces: the head, the word for the value, and the range it left.
    // The value's own word differs by direction - the interpreter writes `inf` for one and `-inf`
    // for the other - so there is one stop per direction and the head and the tail are written the
    // same way in both.
    for (label, word, word_len) in [
        (
            "yev_float_range_stop",
            "yev_float_inf",
            crate::native::INF.len(),
        ),
        (
            "yev_float_range_stop_neg",
            "yev_float_neg_inf",
            crate::native::NEG_INF.len(),
        ),
    ] {
        text.push_str(&format!("{label}:\n"));
        text.push_str("    mov x0, #2\n");
        text.push_str("    adr x1, yev_float_range_head\n");
        text.push_str(&format!(
            "    mov x2, #{}\n",
            crate::native::FLOAT_RANGE_HEAD.len()
        ));
        text.push_str("    bl yev_write\n");
        text.push_str("    mov x0, #2\n");
        text.push_str(&format!("    adr x1, {word}\n"));
        text.push_str(&format!("    mov x2, #{word_len}\n"));
        text.push_str("    bl yev_write\n");
        text.push_str("    mov x0, #2\n");
        text.push_str("    adr x1, yev_float_range_tail\n");
        text.push_str(&format!(
            "    mov x2, #{}\n",
            crate::native::FLOAT_RANGE_TAIL.len()
        ));
        text.push_str("    bl yev_write\n");
        text.push_str("    mov x0, #1\n");
        text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
        text.push_str("    svc #0\n");
    }
    // Two texts are equal when their length words agree and every byte agrees: a text's length sits
    // in the eight bytes before its first byte (part 16 §16.5), so the two lengths are read from
    // there and the bytes only after they match. The answer is 1 or 0 in `x0`, which is what a
    // comparison answers (part 07 §7.9, YEV-TYPE-13). The x86-64 runtime writes the same routine at
    // `compiler/src/native.rs:5990`; this is the same walk with this assembler's addressing.
    text.push_str("yev_text_equal:\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    sub x9, x1, #8\n");
    text.push_str("    ldr x11, [x9]\n");
    text.push_str("    cmp x10, x11\n");
    text.push_str("    b.ne yev_text_equal_no\n");
    text.push_str("    mov x12, #0\n");
    text.push_str("yev_text_equal_byte:\n");
    text.push_str("    cmp x12, x10\n");
    text.push_str("    b.hs yev_text_equal_yes\n");
    text.push_str("    add x13, x0, x12\n");
    text.push_str("    ldrb w14, [x13]\n");
    text.push_str("    add x13, x1, x12\n");
    text.push_str("    ldrb w15, [x13]\n");
    text.push_str("    cmp x14, x15\n");
    text.push_str("    b.ne yev_text_equal_no\n");
    text.push_str("    add x12, x12, #1\n");
    text.push_str("    b yev_text_equal_byte\n");
    text.push_str("yev_text_equal_yes:\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    ret\n");
    text.push_str("yev_text_equal_no:\n");
    text.push_str("    mov x0, #0\n");
    text.push_str("    ret\n");
    // A divisor of zero stops the run with the interpreter's sentence and the interpreter's own
    // constant, which is the same string the x86-64 runtime writes.
    text.push_str("yev_division_stop:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_division\n");
    text.push_str("    mov x2, #");
    text.push_str(&format!("{}\n", crate::native::DIVISION.len()));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    // A remainder by zero stops with its own sentence and its own code: the interpreter reports
    // `error[YEV4011]: remainder by zero`, and the division's stop says "division by zero" under
    // YEV4016. Routing a remainder through the division's stop is what this arm did until a corpus
    // case that takes a remainder by zero at run time said the two are not the same fault.
    text.push_str("yev_remainder_by_zero_stop:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_remainder_by_zero\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::REMAINDER_BY_ZERO.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    text.push_str("yev_overflow_stop:\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_overflow\n");
    text.push_str(&format!("    mov x2, #{}\n", crate::native::OVERFLOW.len()));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    // The words for a failed call belong with the routines that can fail: `yev_write` stops the run
    // through `yev_write_errno`, so a caller that takes this runtime without the errno writer would
    // take a routine that cannot link.
    text.push_str(&errno_writer());
    text
}

/// `yev_write_bytes`: the descriptor in `x0` and a list of bytes in `x1`, whose length is the word
/// at its start and whose elements are eight bytes each. The low byte of each element is written, in
/// runs of `WRITE_CHUNK` through the scratch, and a value outside 0 to 255 stops the run with the
/// interpreter's sentence rather than writing a byte that is not the number the program gave.
///
/// It lives here rather than in `routines()` for the reason the allocator does: it calls
/// `yev_int_text` and `yev_write_handle` for the sentence, and `routines()` is the printing runtime
/// alone, which a caller that writes its own program supplies without the rest.
pub fn write_bytes() -> String {
    let mut text = String::new();
    // `yev_write_bytes`: the descriptor in `x0` and a list of bytes in `x1`, whose length is the word
    // at its start and whose elements are eight bytes each. The low byte of each element is written,
    // in runs of `WRITE_CHUNK` through the scratch, and a value outside 0 to 255 stops the run with
    // the interpreter's sentence rather than writing a byte that is not the number the program gave.
    // The write itself is `yev_write`, which already stops the run on a call the file does not take,
    // so this routine has no failure path of its own to disagree with it.
    text.push_str("yev_write_bytes:\n");
    text.push_str("    sub sp, sp, #48\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    str x19, [sp, #8]\n");
    text.push_str("    str x20, [sp, #16]\n");
    text.push_str("    str x21, [sp, #24]\n");
    text.push_str("    str x22, [sp, #32]\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    text.push_str("    ldr x21, [x20]\n");
    text.push_str("    mov x22, #0\n");
    text.push_str("yev_write_bytes_loop:\n");
    text.push_str("    cmp x22, x21\n");
    text.push_str("    b.hs yev_write_bytes_done\n");
    text.push_str("    adr x23, yev_write_scratch\n");
    text.push_str("    mov x24, #0\n");
    text.push_str("yev_write_bytes_fill:\n");
    text.push_str(&format!(
        "    {}\n",
        mov_wide("x9", crate::native::WRITE_CHUNK)
    ));
    text.push_str("    cmp x24, x9\n");
    text.push_str("    b.hs yev_write_bytes_flush\n");
    text.push_str("    cmp x22, x21\n");
    text.push_str("    b.hs yev_write_bytes_flush\n");
    text.push_str("    mov x9, #8\n");
    text.push_str("    mul x10, x22, x9\n");
    text.push_str("    add x10, x10, #8\n");
    text.push_str("    add x10, x20, x10\n");
    text.push_str("    ldr x11, [x10]\n");
    // One unsigned comparison refuses both ends: a negative value is past 255 read as unsigned.
    text.push_str("    cmp x11, #255\n");
    text.push_str("    b.hi yev_write_bytes_range\n");
    text.push_str("    add x12, x23, x24\n");
    text.push_str("    strb w11, [x12]\n");
    text.push_str("    add x22, x22, #1\n");
    text.push_str("    add x24, x24, #1\n");
    text.push_str("    b yev_write_bytes_fill\n");
    text.push_str("yev_write_bytes_flush:\n");
    text.push_str("    cbz x24, yev_write_bytes_done\n");
    text.push_str("    mov x0, x19\n");
    text.push_str("    mov x1, x23\n");
    text.push_str("    mov x2, x24\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    b yev_write_bytes_loop\n");
    text.push_str("yev_write_bytes_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    ldr x19, [sp, #8]\n");
    text.push_str("    ldr x20, [sp, #16]\n");
    text.push_str("    ldr x21, [sp, #24]\n");
    text.push_str("    ldr x22, [sp, #32]\n");
    text.push_str("    add sp, sp, #48\n");
    text.push_str("    ret\n");
    text.push_str("yev_write_bytes_range:\n");
    text.push_str("    str x11, [sp, #40]\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_byte_range_head\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::BYTE_RANGE_HEAD.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    ldr x0, [sp, #40]\n");
    text.push_str("    bl yev_int_text\n");
    text.push_str("    bl yev_write_handle\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_byte_range_tail\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::BYTE_RANGE_TAIL.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    text
}

/// `yev_text_concat`: the text in `x0` and the text in `x1`, answered as one text holding both, in a
/// block of its own. `yev_text_append`: the same join, growing the first text where it lies when it
/// can, and answering the copying join when it cannot.
///
/// They live here rather than in `routines()` because they call the allocator, and `routines()` is
/// the printing runtime a hand-built program links on its own: a routine there that calls `yev_alloc`
/// makes every such program link the heap as well, which is a coupling the tests that build their
/// own object should not have to know about. `assembly()` emits them after the allocator, which every
/// program that can reach a `+` on two texts has anyway.
///
/// Which of the two a `+` reaches is the lowering's decision, carried as `in_place` on the
/// instruction: the analysis in `compiler/src/unique.rs` sets it when the text on the left is this
/// instruction's own and its run ends here, which is the case a program that builds a text a piece
/// at a time is in - and the case a program that keeps the text is not. The reference back end
/// chooses its routine from the same field (`native.rs`, the `Op::Add` arm on a text). The arm still
/// checks the arena at run time, because the analysis's guarantee is about the reference's arena and
/// this one is a bump pointer.
pub fn text_concat() -> String {
    let mut text = String::new();
    // Two texts are joined by allocating a block for both lengths and the length word in front of
    // them, then copying the first text's bytes and the second's after it (part 07 §7.9). The two
    // texts are kept in `x14` to `x17` across `yev_alloc`, which writes `x0` and `x9` to `x13` - the
    // contract written above `allocator` says so, and this is the second routine to rely on it.
    text.push_str("yev_text_concat:\n");
    // The link register is saved because this routine calls the allocator, and a `bl` overwrites
    // the register the caller's `ret` would have used: without this the routine returns to its own
    // copy tail and loops until the run is killed. Measured: the program printed nothing and the
    // run had to be killed, and the same shape in `yev_open` carries the same save for the same
    // reason.
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    ldr x14, [x9]\n");
    text.push_str("    sub x9, x1, #8\n");
    text.push_str("    ldr x15, [x9]\n");
    text.push_str("    mov x16, x0\n");
    text.push_str("    mov x17, x1\n");
    // The request is the two lengths and nothing else. The allocator writes the count word in front
    // of them itself, so asking for eight more bytes - which this routine did until the growth
    // arrived - gave every block it made eight bytes of slack that no text could use, and that slack
    // is what made a block's end uncomputable from the text's length: the growth below asks whether
    // a block ends where the arena's next one begins, and it can only answer that from the length if
    // every producer asks for the length alone.
    text.push_str("    add x0, x14, x15\n");
    text.push_str("    bl yev_alloc\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    add x10, x14, x15\n");
    text.push_str("    str x10, [x9]\n");
    text.push_str("    mov x11, #0\n");
    text.push_str("yev_text_concat_first:\n");
    text.push_str("    cmp x11, x14\n");
    text.push_str("    b.hs yev_text_concat_second_start\n");
    text.push_str("    add x12, x16, x11\n");
    text.push_str("    ldrb w13, [x12]\n");
    text.push_str("    add x12, x0, x11\n");
    text.push_str("    strb w13, [x12]\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    b yev_text_concat_first\n");
    text.push_str("yev_text_concat_second_start:\n");
    text.push_str("    mov x11, #0\n");
    text.push_str("yev_text_concat_second:\n");
    text.push_str("    cmp x11, x15\n");
    text.push_str("    b.hs yev_text_concat_done\n");
    text.push_str("    add x12, x17, x11\n");
    text.push_str("    ldrb w13, [x12]\n");
    text.push_str("    add x12, x14, x11\n");
    text.push_str("    add x12, x0, x12\n");
    text.push_str("    strb w13, [x12]\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    b yev_text_concat_second\n");
    text.push_str("yev_text_concat_done:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    ret\n");
    text
}

/// `yev_text_append`: the text in `x0` and the text in `x1`, answered as the first text with the
/// second's bytes on its end.
///
/// The first text is grown where it lies when its block is the last one the arena handed out, and
/// the copying join answers the rest. Growing is worth a routine of its own because a program that
/// builds a text a piece at a time copies what it has built once per piece otherwise, which makes
/// the heap cost of `n` appends about `n` squared: measured on the tree before this routine existed,
/// a two-byte piece in a loop ran 250 turns and stopped, and the same program runs 32,764 turns now,
/// at the top level of a file or inside a function: the analysis reaches both, and the append the
/// analysis does not clear still copies.
///
/// Two questions, in this order, and both have to be answered yes before anything is written:
///
/// - Does the first text's block end where the arena's next block begins? A block ends `round8(length)`
///   past the text's first byte, because that is what every producer asks the allocator for, so this
///   is a comparison of two numbers and not a search. A literal's block is in `.rodata`, and a text
///   with anything allocated after it has the bump pointer past its end, so neither answers yes.
/// - Does the grown block fit in the region? The quantity is the same one the allocator checks before
///   it writes a count word, so a grow is taken exactly when an allocation of the same size would
///   have been. A grow that does not fit is not a stop: it falls through to the copying join, whose
///   own allocation is what stops a run that has no room, because the stop belongs to the allocator.
///
/// The bump pointer is left at the grown block's end rounded up to eight - where the allocator would
/// have left it, so every block it hands out afterwards is still aligned.
///
/// There is no third check on the count word in front of the text's bytes. It holds the text's own
/// length for every text the allocator made, and the first question already establishes that the
/// block ends where nothing else begins, so a comparison of that word with the length the routine
/// read from it would compare a value with itself: it would read as a check and could not fail.
pub fn text_append() -> String {
    let mut text = String::new();
    text.push_str("yev_text_append:\n");
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x30, [sp]\n");
    text.push_str("    sub x9, x0, #8\n");
    text.push_str("    ldr x14, [x9]\n");
    text.push_str("    sub x9, x1, #8\n");
    text.push_str("    ldr x15, [x9]\n");
    text.push_str("    mov x16, x0\n");
    text.push_str("    mov x17, x1\n");
    // First question: the first text's block ends at the arena's next block.
    text.push_str("    adr x9, yev_heap_next\n");
    text.push_str("    ldr x9, [x9]\n");
    text.push_str("    add x10, x14, #7\n");
    text.push_str("    mov x12, #8\n");
    text.push_str("    udiv x10, x10, x12\n");
    text.push_str("    mul x10, x10, x12\n");
    text.push_str("    add x10, x16, x10\n");
    text.push_str("    cmp x10, x9\n");
    text.push_str("    b.ne yev_text_append_copy\n");
    // Third question: the grown block fits in the region.
    text.push_str("    add x11, x14, x15\n");
    text.push_str("    add x10, x11, #7\n");
    text.push_str("    udiv x10, x10, x12\n");
    text.push_str("    mul x10, x10, x12\n");
    text.push_str("    add x10, x16, x10\n");
    text.push_str("    adr x13, yev_heap_end\n");
    text.push_str("    cmp x10, x13\n");
    text.push_str("    b.hi yev_text_append_copy\n");
    // The bump pointer becomes the grown block's end, and it cannot move backwards: the first
    // condition established that it was the old block's end, `round8(len1)` past the text, and
    // `round8` only grows, so the new end is at or above where the pointer already was.
    text.push_str("    adr x13, yev_heap_next\n");
    text.push_str("    str x10, [x13]\n");
    text.push_str("    sub x9, x16, #8\n");
    text.push_str("    str x11, [x9]\n");
    text.push_str("    mov x11, #0\n");
    text.push_str("yev_text_append_loop:\n");
    text.push_str("    cmp x11, x15\n");
    text.push_str("    b.hs yev_text_append_done\n");
    text.push_str("    add x12, x17, x11\n");
    text.push_str("    ldrb w13, [x12]\n");
    text.push_str("    add x12, x16, x14\n");
    text.push_str("    add x12, x12, x11\n");
    text.push_str("    strb w13, [x12]\n");
    text.push_str("    add x11, x11, #1\n");
    text.push_str("    b yev_text_append_loop\n");
    text.push_str("yev_text_append_done:\n");
    text.push_str("    mov x0, x16\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    ret\n");
    // Nothing has been written at this point, so the arena is exactly as it was: the frame is given
    // back and the copying join takes the call, with the two handles still in `x0` and `x1` where it
    // reads them.
    text.push_str("yev_text_append_copy:\n");
    text.push_str("    ldr x30, [sp]\n");
    text.push_str("    add sp, sp, #16\n");
    text.push_str("    b yev_text_concat\n");
    text
}

/// The runtime's own strings, written last for the same reason a program's are: a string's bytes
/// are not instructions, and four bytes of text between two instructions put the next one off its
/// four-byte boundary.
/// The assumption this text rests on: it is instructions and it is emitted where a program puts it,
/// so the offset it starts at has to be a multiple of four. This assembler has no directive that
/// aligns what follows - `.text`, `.bss`, `.data`, `.space`, `.quad` and `.ascii` are all it has -
/// so a program that writes data between its instructions and this runtime puts every branch here
/// off its word. Measured on tree 4413958: a hand-built program with a nine-byte path between its
/// `_start` and this text could not be linked once a routine here grew a `bl`, and the linker's
/// words were "the call at 0x401b85 reaches a name -2949 bytes away, and a branch is counted in
/// words".
pub fn runtime_strings(module: &Module) -> String {
    let mut text = String::new();
    // One space, the separator `print` writes between two values.
    text.push_str("yev_space:\n    .ascii \" \"\n");
    // The three pieces of a list's text form: the brackets around the values and the separator
    // between them, which is what the interpreter's `join(", ")` writes.
    text.push_str("yev_open_bracket:\n    .ascii \"[\"\n");
    text.push_str("yev_comma_space:\n    .ascii \", \"\n");
    text.push_str("yev_close_bracket:\n    .ascii \"]\"\n");
    // The pieces of the sentence a `text_byte` that reads outside its text stops with: the
    // interpreter's own words, with the numbers this run had between them.
    for (label, sentence) in [
        ("yev_text_byte_head", crate::native::TEXT_BYTE_HEAD),
        ("yev_text_byte_middle", crate::native::TEXT_BYTE_MIDDLE),
        ("yev_text_byte_tail", crate::native::TEXT_BYTE_TAIL),
        ("yev_file_size", crate::native::NO_TABLE_ROOM),
        ("yev_subsequence_head", crate::native::SUBSEQUENCE_HEAD),
        ("yev_subsequence_middle", crate::native::SUBSEQUENCE_MIDDLE),
        (
            "yev_subsequence_between",
            crate::native::SUBSEQUENCE_BETWEEN,
        ),
        ("yev_subsequence_tail", crate::native::SUBSEQUENCE_TAIL),
    ] {
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(sentence)
        ));
    }
    // The pieces of the two sentences a `text_slice` that cannot be taken stops with. The numbers
    // between them are the run's own, so the words are the interpreter's character for character.
    for (label, sentence) in [
        ("yev_text_slice_head", crate::native::TEXT_SLICE_HEAD),
        ("yev_text_slice_long", crate::native::TEXT_SLICE_LONG),
        ("yev_text_slice_to", crate::native::TEXT_SLICE_TO),
        ("yev_text_slice_not_one", crate::native::TEXT_SLICE_NOT_ONE),
        (
            "yev_text_slice_cut_head",
            crate::native::TEXT_SLICE_CUT_HEAD,
        ),
        ("yev_text_slice_cut_and", crate::native::TEXT_SLICE_CUT_AND),
        (
            "yev_text_slice_cut_tail",
            crate::native::TEXT_SLICE_CUT_TAIL,
        ),
    ] {
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(sentence)
        ));
    }
    // The sentence a division by zero stops with, which is the interpreter's own (part 07).
    text.push_str(&format!(
        "yev_division:\n    .ascii {}\n",
        crate::yma::ascii_literal(crate::native::DIVISION)
    ));
    // The sentence a remainder by zero stops with: the interpreter's, and a different code from a
    // division's, because a remainder by zero is not a division by zero (part 16 §16.2).
    text.push_str(&format!(
        "yev_remainder_by_zero:\n    .ascii {}\n",
        crate::yma::ascii_literal(crate::native::REMAINDER_BY_ZERO)
    ));
    // The same stop for an integer that leaves the range, which is the sentence the interpreter
    // raises for it (part 17 §17.4) - one routine, reached from every guarded operation.
    text.push_str(&format!(
        "yev_overflow:\n    .ascii {}\n",
        crate::yma::ascii_literal(crate::native::OVERFLOW)
    ));
    // The sentence a float that leaves the range stops with: the interpreter's three pieces, so the
    // bytes agree with it and with the x86-64 runtime, which writes the same three labels.
    for (label, piece) in [
        ("yev_float_range_head", crate::native::FLOAT_RANGE_HEAD),
        ("yev_float_inf", crate::native::INF),
        ("yev_float_neg_inf", crate::native::NEG_INF),
        ("yev_float_range_tail", crate::native::FLOAT_RANGE_TAIL),
    ] {
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(piece)
        ));
    }
    // The sentence a conversion that cannot hold its value stops with: the head names `YEV5021`
    // because that is the code the validator gives this stop, and the tail is the interpreter's own
    // (part 16 §16.2 - the sentence is the same both ways, the codes are not).
    for (label, piece) in [
        ("yev_convert_head", crate::native::CONVERT_HEAD),
        ("yev_convert_tail", crate::native::CONVERT_TAIL),
    ] {
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(piece)
        ));
    }
    text.push_str("yev_true:\n    .ascii \"true\"\n");
    text.push_str("yev_false:\n    .ascii \"false\"\n");
    // Each of the four is padded to a whole number of words, because these bytes are written in the
    // code's own section: an instruction after a sentence whose length is not a multiple of four
    // lands off its boundary, and the linker says so as a branch reaching a name a number of bytes
    // that is not a word away. The padding is zero bytes and nothing reads them: the length each
    // write is given is the sentence's own.
    for (label, sentence) in [
        ("yev_task_failed_head", crate::native::TASK_FAILED_HEAD),
        ("yev_task_failed_parent", crate::native::TASK_FAILED_PARENT),
        (
            "yev_task_failed_program",
            crate::native::TASK_FAILED_PROGRAM,
        ),
        ("yev_task_failed_close", crate::native::TASK_FAILED_CLOSE),
    ] {
        let pad = (4 - sentence.len() % 4) % 4;
        let padded = format!("{}{}", sentence, "\0".repeat(pad));
        text.push_str(&format!(
            "{label}:\n    .ascii {}\n",
            crate::yma::ascii_literal(&padded)
        ));
    }

    // The drain last, because its text is the one part of the runtime that depends on the program:
    // it dispatches on the site numbers `spawnable` gives the module's functions.
    text.push_str(&task_report());
    text.push_str(&drain(module));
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
    // A loop that cannot leave is refused here for the same reason the x86-64 back end refuses it,
    // with the same sentence from the same function: the interpreter stops such a run at its
    // ceiling with YEV4042 (part 17 §17.4) and this arm does not count statements, so compiling it
    // hands back a program that never stops. Found by the correspondence test, which ran one such
    // program for five seconds and got nothing.
    for function in &module.functions {
        if let Some(reason) = crate::native::unending(module, function) {
            return Err(Diagnostic::new(
                crate::diagnostic::Phase::Lower,
                crate::lower::NOT_COMPILED,
                crate::native::unending_sentence(&function.name, &reason),
                crate::span::Span { start: 0, end: 0 },
            ));
        }
    }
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
        text.push_str(&body(module, function, &mut strings, &results)?);
    }
    // The two heads a `panic` or an `assert` report begins with: the interpreter's numbers, so a stop
    // reads the same on either path.
    for (label, assertion) in [("yev_panic_head", false), ("yev_panic_head_assert", true)] {
        strings.push((label.to_string(), crate::native::panic_head(assertion)));
    }
    // A report ends its line, whether or not the sentence the lowering built carries one.
    strings.push(("yev_panic_end".to_string(), "\n".to_string()));
    // The pieces of the out-of-range sentence for a list position: two run-time numbers go between
    // them, so the sentence is written in three parts around two prints (part 16 §16.5).
    for (label, piece) in [
        ("yev_at_head", crate::native::AT_HEAD),
        ("yev_at_middle", crate::native::AT_MIDDLE),
        ("yev_at_tail", crate::native::AT_TAIL),
    ] {
        strings.push((label.to_string(), piece.to_string()));
    }
    // A function's written name, for the block a function value is: the value carries the address to
    // call, the name a report prints and that name's length, which is what the reference's block
    // holds (`native.rs`, the `Inst::Func` arm).
    for function in &module.functions {
        strings.push((
            format!("yev_function_name_{}", entry(&function.name)),
            crate::link::written_name(&function.name).to_string(),
        ));
    }
    // A trap's sentence, one per distinct reason in a function, under the label the reference gives
    // it: a trap is a path the source says the program does not take, and the run says which
    // construct it was in the module's own words (part 12 §12.8).
    for function in &module.functions {
        for (index, reason) in crate::native::trap_reasons(function).iter().enumerate() {
            strings.push((
                format!("yev_trap_{}_{}", entry(&function.name), index),
                crate::native::trap_message(function, reason),
            ));
        }
    }
    // The depth sentence of every function, after the program's own literals so a reader looking for
    // the first literal of a program finds it first.
    for function in &module.functions {
        strings.push((
            format!("yev_depth_message_{}", entry(&function.name)),
            crate::native::depth_sentence(&function.name),
        ));
    }
    // The allocator and the heap it hands out of, together: `routines()` is the printing runtime
    // alone, because a caller that writes its own program supplies its own sections and would
    // otherwise get a reference to a heap it never emitted (tests/aarch64_print.rs does exactly
    // that, and the first run of this change refused to link it).
    text.push_str(&allocator());
    text.push_str(&fault());
    text.push_str(&task_room());
    text.push_str(&list_grow());
    text.push_str(&map_routines());
    text.push_str(&text_concat());
    text.push_str(&text_append());
    text.push_str(&int_text());
    text.push_str(&write_bytes());
    text.push_str(&opener());
    text.push_str(&reader());
    text.push_str(&float_routines());
    // A float that does not fit an `Int64` stops with the sentence the interpreter raises for it and
    // the code the validator gives it: `x0` holds the value's bits, which are printed as the
    // interpreter prints them, so the sentence names the value that did not fit.
    text.push_str("yev_convert_stop:\n");
    // The routine does not return - it writes the sentence and exits - so nothing here has to be
    // restored, and only the two registers that hold the text across the writes are saved.
    text.push_str("    sub sp, sp, #16\n");
    text.push_str("    str x19, [sp]\n");
    text.push_str("    str x20, [sp, #8]\n");
    text.push_str("    bl yev_float_text\n");
    text.push_str("    mov x19, x0\n");
    text.push_str("    mov x20, x1\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_convert_head\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::CONVERT_HEAD.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    mov x1, x19\n");
    text.push_str("    mov x2, x20\n");
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #2\n");
    text.push_str("    adr x1, yev_convert_tail\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::CONVERT_TAIL.len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    text.push_str(".globl _start\n_start:\n");
    // The program's entry, then the exit call. The x86 `_start` drains the tasks a program never
    // joined after this; there are no tasks on this target yet, so there is nothing to drain, and
    // the status is 0 because a program that only prints has not produced one.
    text.push_str(&format!("    bl {}\n", entry(function_name(module))));
    // The tasks a program never joined run before the run ends (part 13 §13.4), so the queue is
    // drained to its end here - with 0, which is the identity no task has.
    text.push_str("    mov x0, #0\n");
    text.push_str("    bl yev_drain\n");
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
    text.push_str(&runtime_strings(module));
    text.push_str(&opener_strings());
    // The heap last and in its own section: a section's bytes are placed as one, and a writable
    // region in the middle of the code would put the instructions after it off their four-byte
    // boundary and take the reach of every `adr` that crosses it with them.
    text.push_str(&float_state());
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

/// How a value is represented, which is a different question from what it is.
///
/// The type map (`crate::native::types_of`) answers what a value is, such as an `Int64`, a
/// `String` or a `List<Float64>`. This answers how the bits in its slot are laid out: a literal
/// with a label and a byte count the emitter generated for it, a text built at run time with its
/// length word in front of its bytes, an integer, a float, a bool, a list, a struct, a function
/// value.
///
/// The two are not interchangeable and neither can be derived from the other: a type says
/// `String` for a literal and for a text built at run time, and the print and write arms act on
/// the difference; a literal's label is generated per constant and no type can supply it. A value
/// this map does not know is refused by name where an arm needs it, never defaulted.
#[derive(Clone)]
enum Representation {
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
    /// A list: the pointer is in the slot, the length is the first word it points at, and the
    /// values follow.
    List,
    /// A struct: the value is its fields in the declaration's order, one slot each, starting at the
    /// value's own slot. There is no block and no header - a struct on this target is its slots.
    Struct,
    /// A function value: a handle to a block holding the address to call, the name a report prints
    /// and that name's length.
    Function,
    /// A tuple: the elements in the slots after its own, in order, each taking the slots its type
    /// needs. There is no block and no header, the same as a struct.
    Tuple,
    /// A set: a handle to a block holding the count at the handle, the end of the block at
    /// `handle - 16`, one word of header beside it that nothing reads yet, and the elements after
    /// the handle, in the order first written.
    Set,
    /// A map: the same block as a set, with a value's slots after each key.
    Map,
}

/// The representation a value of this type has when it crosses a block boundary or comes back from
/// a call: what the slot holds, in the vocabulary above. `None` is a kind this back end has no
/// representation for - an optional, a range, a task, or `Unit`, which takes no slot at all - and
/// every caller refuses a `None` by name rather than leaving the slot unrecorded.
fn representation_of(ty: &Type) -> Option<Representation> {
    match ty {
        Type::I64 => Some(Representation::Int),
        Type::Bool => Some(Representation::Bool),
        Type::F64 => Some(Representation::Float),
        Type::String => Some(Representation::Text),
        Type::Struct(_) => Some(Representation::Struct),
        Type::Tuple(_) => Some(Representation::Tuple),
        Type::Set(_) => Some(Representation::Set),
        Type::Map(_, _) => Some(Representation::Map),
        Type::List(_) => Some(Representation::List),
        Type::Function(_, _) => Some(Representation::Function),
        // A file handle is a whole number in a slot, and an enum is its case's tag in one: both are
        // read as integers by everything that reads them.
        Type::File | Type::Enum(_) => Some(Representation::Int),
        Type::Unit | Type::Optional(_) | Type::Range | Type::Task(_) => None,
    }
}

/// One function's assembly.
///
/// Every value lives in a stack slot rather than in a register. A call clobbers the registers a
/// value could be in - the argument registers are the caller's to lose - so a value that has to
/// survive a call cannot be held in one. A slot costs a store and a load and removes the question.
fn body(
    module: &Module,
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
    // The next free slot. A value usually takes one, but a struct is its fields in the declaration's
    // order and takes one slot per field, which is what makes a field the slot at its index and a
    // copy of a struct a copy of every slot (part 16 §16.5, and the reference's `slots_of`).
    let mut next_slot = 1usize;
    // What each value is. A slot holds bits and the bits do not say what they mean, so the type of
    // every value is carried here, once, and read wherever an arm needs to know what it is holding:
    // which declaration a field's index belongs to, which enum a case name belongs to, and what a
    // value prints as. It is the reference's `types_of` (`native.rs`), the same pass over the same
    // function, so the two back ends answer "what is this value" the same way.
    let types = crate::native::types_of(module, function)?;

    let mut representations: std::collections::HashMap<ValueId, Representation> =
        std::collections::HashMap::new();
    // The element type of every list this function makes. `At` answers an element, and the kind of
    // that element is what a conversion of it has to see: without this, a float read out of a list is
    // an integer as far as the emitter knows, and `values[i] as Int64` is refused as a conversion of
    // a whole number. The type is the list's own, so this is the lowering's answer and not a guess.
    for block in &function.blocks {
        for instruction in &block.insts {
            // How many slots a value takes is the type map's answer, not a second list: a struct is
            // its fields in the declaration's order, an optional is its tag and the value, a range
            // is its two bounds and its own slot, and everything else is one. The list this replaces
            // had to be kept in step with the arms by hand, and every time it fell behind a wide
            // value took one slot and the rest of it landed on whatever the frame held next.
            let width = match instruction {
                Inst::Param { dst, .. }
                | Inst::Const { dst, .. }
                | Inst::Call { dst, .. }
                | Inst::Bin { dst, .. }
                | Inst::Open { dst, .. }
                | Inst::ReadText { dst, .. }
                | Inst::Copy { dst, .. }
                | Inst::List { dst, .. }
                | Inst::Length { dst, .. }
                | Inst::At { dst, .. }
                | Inst::TextSlice { dst, .. }
                | Inst::Convert { dst, .. }
                | Inst::Field { dst, .. }
                | Inst::Build { dst, .. }
                | Inst::Func { dst, .. }
                | Inst::Closure { dst, .. }
                | Inst::CallValue { dst, .. }
                | Inst::IntText { dst, .. }
                | Inst::TextLength { dst, .. }
                | Inst::TextByte { dst, .. }
                | Inst::Subsequence { dst, .. }
                | Inst::Append { dst, .. }
                | Inst::ReadBytes { dst, .. }
                | Inst::Case { dst, .. }
                | Inst::IsCase { dst, .. }
                | Inst::CaseField { dst, .. }
                | Inst::Some { dst, .. }
                | Inst::None { dst, .. }
                | Inst::IsSome { dst, .. }
                | Inst::Unwrap { dst, .. }
                | Inst::Range { dst, .. }
                | Inst::RangeFrom { dst, .. }
                | Inst::RangeTo { dst, .. }
                // A tuple is its elements and a position is its element's slots: both were in the
                // list below that gives a value a slot and in neither list that gives it a width, so
                // each took zero slots and the next value took the same one. Measured on 84ca906:
                // `let nested = (1, (2, 3)); print((nested.1).0);` answered `1` where the
                // interpreter answers `2`, because the outer tuple overwrote the inner one.
                | Inst::Tuple { dst, .. }
                | Inst::Element { dst, .. }
                | Inst::Set { dst, .. }
                | Inst::SetHas { dst, .. }
                | Inst::SetValues { dst, .. }
                | Inst::Map { dst, .. }
                | Inst::MapGet { dst, .. }
                | Inst::MapHas { dst, .. }
                | Inst::MapKeys { dst, .. }
                | Inst::MapValues { dst, .. }
                | Inst::Spawn { dst, .. }
                | Inst::Phi { dst, .. } => crate::native::slots_of(module, &types[dst.0 as usize]),
                _ => 0,
            };
            let dst = match instruction {
                Inst::Param { dst, .. }
                | Inst::Const { dst, .. }
                | Inst::Call { dst, .. }
                | Inst::Bin { dst, .. }
                | Inst::Open { dst, .. }
                | Inst::ReadText { dst, .. }
                | Inst::Copy { dst, .. }
                | Inst::List { dst, .. }
                | Inst::Length { dst, .. }
                | Inst::At { dst, .. }
                | Inst::TextSlice { dst, .. }
                | Inst::Convert { dst, .. }
                | Inst::Field { dst, .. }
                | Inst::Build { dst, .. }
                | Inst::Func { dst, .. }
                | Inst::Closure { dst, .. }
                | Inst::CallValue { dst, .. }
                | Inst::IntText { dst, .. }
                | Inst::TextLength { dst, .. }
                | Inst::TextByte { dst, .. }
                | Inst::Subsequence { dst, .. }
                | Inst::Append { dst, .. }
                | Inst::ReadBytes { dst, .. }
                | Inst::Case { dst, .. }
                | Inst::IsCase { dst, .. }
                | Inst::CaseField { dst, .. }
                | Inst::Some { dst, .. }
                | Inst::None { dst, .. }
                | Inst::IsSome { dst, .. }
                | Inst::Unwrap { dst, .. }
                | Inst::Range { dst, .. }
                | Inst::RangeFrom { dst, .. }
                | Inst::RangeTo { dst, .. }
                | Inst::Tuple { dst, .. }
                | Inst::Element { dst, .. }
                | Inst::Set { dst, .. }
                | Inst::SetHas { dst, .. }
                | Inst::SetValues { dst, .. }
                | Inst::Map { dst, .. }
                | Inst::MapGet { dst, .. }
                | Inst::MapHas { dst, .. }
                | Inst::MapKeys { dst, .. }
                | Inst::MapValues { dst, .. }
                | Inst::Spawn { dst, .. }
                | Inst::Phi { dst, .. } => *dst,
                _ => continue,
            };
            slots.insert(dst, next_slot);
            next_slot += width;
        }
    }
    // A function whose result takes more than one slot receives a pointer to the caller's slots in
    // `x0` and keeps it in a slot of its own for the whole body, because the registers are the body's
    // to lose. The slot is taken after the pass so no value can have it.
    // How many of this body's parameters are the captures of the anonymous function it is the body
    // of. A lifted body's parameters are its captures first and then the closure's own arguments,
    // and this number is the only place that boundary is written down: nothing in the types says it,
    // and the count in the closure's block is a run-time value, which is too late to decide which
    // register an argument arrives in.
    let captures = function.captures;
    // Where each parameter's slots are, by position. A capture's slots are filled from the closure's
    // block in the prologue, and the prologue runs before the instructions that would have said
    // where those slots are.
    let mut param_slots: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for block in &function.blocks {
        for instruction in &block.insts {
            if let Inst::Param { dst, index } = instruction {
                param_slots.insert(*index, slots[dst]);
            }
        }
    }
    let sret = if crate::native::slots_of(module, &function.result) > 1 {
        let slot = next_slot;
        next_slot += 1;
        Some(slot)
    } else {
        None
    };
    let frame = ((16 + 8 * next_slot) as u64).div_ceil(16) * 16;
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
    if let Some(slot) = sret {
        // The caller's slots, kept for the whole body: the registers the body uses are its own to
        // lose, and `Return` is the last thing it does.
        // The pointer to the caller's slots is the second register, because the first is the
        // block register every call writes - zero for a call that names its callee.
        text.push_str(&format!("    str x1, [sp, #{}]\n", offset_of(slot)));
    }
    if captures > 0 {
        // The closure's block arrived in `x0`, the hidden first parameter a call through a value
        // passes ahead of the closure's own arguments. Its header is four words - the address, the
        // name, the name's length and the capture count - so capture `i` is the word at `32 + 8i`,
        // and it is copied into the slot of parameter `i`. The count is the compile-time one, so the
        // copy is unrolled and takes no counter and no loop.
        for index in 0..captures {
            let slot = param_slots[&index];
            text.push_str(&format!("    ldr x9, [x0, #{}]\n", 32 + 8 * index));
            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
        }
    }
    // The call depth is the language's, not the machine's: a recursion the interpreter stops at two
    // hundred frames has to stop here at the same frame, or the program runs until the process's
    // stack gives out - which is not a stop the language promised and not the sentence it promised.
    // Counted in every prologue rather than only in functions the checker can see recursing,
    // because a recursion it cannot see is exactly the one that would run away.
    let depth_ok = format!("{}.depth_ok", entry(&function.name));
    let depth_message = format!("yev_depth_message_{}", entry(&function.name));
    text.push_str("    adr x9, yev_depth\n");
    text.push_str("    ldr x10, [x9]\n");
    text.push_str("    add x10, x10, #1\n");
    text.push_str("    str x10, [x9]\n");
    text.push_str(&format!(
        "    cmp x10, #{}\n",
        crate::interp::MAX_CALL_DEPTH + 1
    ));
    text.push_str(&format!("    b.lo {depth_ok}\n"));
    text.push_str("    mov x0, #2\n");
    // A string's label points at its length word, and the bytes follow it: the message starts eight
    // bytes in, which is why the pointer is moved rather than used as it arrives.
    text.push_str(&format!("    adr x1, {depth_message}\n"));
    text.push_str("    add x1, x1, #8\n");
    text.push_str(&format!(
        "    mov x2, #{}\n",
        crate::native::depth_sentence(&function.name).len()
    ));
    text.push_str("    bl yev_write\n");
    text.push_str("    mov x0, #1\n");
    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
    text.push_str("    svc #0\n");
    text.push_str(&format!("{depth_ok}:\n"));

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
                    // A function whose result is wide took `x0` for the pointer to the caller's
                    // slots, so every parameter arrives one register later than its position.
                    // A lifted body is a third case: `x0` holds its closure's block, the prologue
                    // has copied its captures out of that block into their own slots, and its first
                    // own argument is in `x1`. So a capture is not read from a register at all, and
                    // every argument is one register later than its position among the arguments.
                    if captures > 0 && *index < captures {
                        // The slot is already filled by the prologue; only the kind has to be
                        // recorded, because it is the parameter's type that says whether a slot
                        // holds text or a number.
                        match function.params.get(*index) {
                            Some(Type::I64) => {
                                representations.insert(*dst, Representation::Int);
                            }
                            Some(Type::Bool) => {
                                representations.insert(*dst, Representation::Bool);
                            }
                            Some(Type::String) => {
                                representations.insert(*dst, Representation::Text);
                            }
                            Some(Type::F64) => {
                                representations.insert(*dst, Representation::Float);
                            }
                            // A captured tuple is copied out of the block whole by the prologue,
                            // so the slots hold a tuple and a reader of this slot is told so.
                            Some(Type::Tuple(_)) => {
                                representations.insert(*dst, Representation::Tuple);
                            }
                            _ => {}
                        }
                        continue;
                    }
                    // `x0` is the block register, which every call writes: the closure's block
                    // here, and zero for a call that names its callee. So the first own argument is
                    // in `x1`, and one more register later when the result is wide.
                    let register = index - captures + 1 + usize::from(sret.is_some());
                    if register >= 8 {
                        return Err(refusal(format!(
                            "parameter {} of `{}`: this back end passes the first eight in \
                             registers, and the ones after that on the stack, which it does not \
                             write yet",
                            index, function.name
                        )));
                    }
                    let slot = slots[dst];
                    let width = function
                        .params
                        .get(*index)
                        .map(|ty| crate::native::slots_of(module, ty))
                        .unwrap_or(1);
                    if width > 1 {
                        // A wide parameter arrives as a pointer to the caller's slots and is copied
                        // into this frame's own, so the body sees the layout `Build` writes and
                        // `Field` reads. It is a copy and not an alias because a struct is a value:
                        // a callee that could write through the pointer would change its caller's
                        // struct, which the language does not allow.
                        for step in 0..width {
                            text.push_str(&format!("    ldr x2, [x{register}, #{}]\n", 8 * step));
                            text.push_str(&format!(
                                "    str x2, [sp, #{}]\n",
                                offset_of(slot + step)
                            ));
                        }
                        // The wide path is the same copy for every type that takes more than one
                        // slot, so what the slot holds comes from the parameter's own type: a tuple
                        // is a tuple and not a struct, and a reader of this slot is told which.
                        let wide = match function.params.get(*index) {
                            Some(Type::Tuple(_)) => Representation::Tuple,
                            _ => Representation::Struct,
                        };
                        representations.insert(*dst, wide);
                        continue;
                    }
                    text.push_str(&format!(
                        "    str x{}, [sp, #{}]\n",
                        register,
                        offset_of(slot)
                    ));
                    // The kind is the parameter's type, not the register it arrived in: an argument
                    // is a value, and what a register holds says nothing about what the value is.
                    match function.params.get(*index) {
                        // A tuple that takes one slot is still a tuple: `(1,)` is a value of its own
                        // type, and a reader that asked what it is gets that answer.
                        Some(Type::Tuple(_)) => {
                            representations.insert(*dst, Representation::Tuple);
                        }
                        Some(Type::I64) => {
                            representations.insert(*dst, Representation::Int);
                        }
                        Some(Type::Bool) => {
                            representations.insert(*dst, Representation::Bool);
                        }
                        // A text argument is a pointer with its length in the eight bytes before it:
                        // a literal is emitted that way and so is a text the program read, so a
                        // callee reads the length from the value it was given.
                        Some(Type::String) => {
                            representations.insert(*dst, Representation::Text);
                        }
                        // A `Float64` argument arrives in an `x` register like any other eight
                        // bytes, and its kind is what says those bytes are a number rather than an
                        // integer. Without it the arithmetic arm meets a value it cannot name and
                        // refuses the spec's own case through a sentence about text parameters.
                        Some(Type::F64) => {
                            representations.insert(*dst, Representation::Float);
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
                            representations.insert(*dst, Representation::Int);
                        }
                        Constant::Bool(value) => {
                            text.push_str(&format!("    mov x9, #{}\n", u8::from(*value)));
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slot)));
                            representations.insert(*dst, Representation::Bool);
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
                            representations.insert(*dst, Representation::Str { label, length });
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
                            representations.insert(*dst, Representation::Float);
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
                    dst,
                    op,
                    lhs,
                    rhs,
                    in_place,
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
                    // Two texts compare by value: the length words and then the bytes, which is what
                    // `yev_text_equal` walks. Equality is the only text operation this back end
                    // writes; concatenation is not, and neither is any other operation on a text, so
                    // those are still refused by name rather than emitted as a comparison of the two
                    // pointers - a valid encoding of a different program.
                    // A map or a set compares by what it holds, not by the handle it is: the
                    // interpreter compares the entries, so comparing two handles would answer a
                    // different program's question.
                    let left_type = types[lhs.0 as usize].clone();
                    let right_type = types[rhs.0 as usize].clone();
                    if matches!(left_type, Type::Map(_, _) | Type::Set(_))
                        || matches!(right_type, Type::Map(_, _) | Type::Set(_))
                    {
                        if !matches!(op, crate::yir::Op::Eq | crate::yir::Op::NotEq) {
                            return Err(refusal(format!(
                                "`{op:?}` on a map or a set in `{}`: the only operation this back \
                                 end writes on one is a comparison of what it holds",
                                function.name
                            )));
                        }
                        let (key_type, value_type) = match (&left_type, &right_type) {
                            (Type::Map(key, value), _) | (_, Type::Map(key, value)) => {
                                ((**key).clone(), (**value).clone())
                            }
                            (Type::Set(element), _) | (_, Type::Set(element)) => {
                                ((**element).clone(), Type::Unit)
                            }
                            _ => unreachable!("a map or a set is on one side"),
                        };
                        let Some(kind) = crate::native::key_kind(&key_type) else {
                            return Err(refusal(format!(
                                "a comparison of two `{}` in `{}`: this back end has no \
                                 comparison for that key type",
                                key_type.written(),
                                function.name
                            )));
                        };
                        if !matches!(value_type, Type::Unit | Type::I64 | Type::Bool) {
                            // Said as the gap it is: the interpreter compares a map's values
                            // structurally and this back end compares the words in their slots, so a
                            // program the interpreter runs does not build here. A sentence that
                            // dressed that as a rule of the language would be the shape of the list
                            // print refusal that claimed the checker refused it.
                            return Err(refusal(format!(
                                "a comparison of two maps of `{}` in `{}`: this back end compares a \
                                 map's values word by word and has no structural comparison yet, so \
                                 a program the interpreter runs does not build here",
                                value_type.written(),
                                function.name
                            )));
                        }
                        let key_slots = crate::native::slots_of(module, &key_type);
                        let value_slots = match value_type {
                            Type::Unit => 0,
                            _ => crate::native::slots_of(module, &value_type),
                        };
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*left)));
                        text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*right)));
                        text.push_str(&format!("    mov x2, #{key_slots}\n"));
                        text.push_str(&format!("    mov x3, #{value_slots}\n"));
                        text.push_str(&format!("    mov x4, #{kind}\n"));
                        text.push_str("    bl yev_map_equal\n");
                        if matches!(op, crate::yir::Op::NotEq) {
                            text.push_str("    mov x9, #1\n");
                            text.push_str("    sub x9, x9, x0\n");
                            text.push_str("    mov x0, x9\n");
                        }
                        let Some(target) = slots.get(dst).copied() else {
                            return Err(refusal(format!(
                                "a comparison in `{}` with nowhere to live",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target)));
                        representations.insert(*dst, Representation::Bool);
                        continue;
                    }
                    if matches!(types[lhs.0 as usize], Type::String)
                        || matches!(types[rhs.0 as usize], Type::String)
                    {
                        let equality = matches!(op, crate::yir::Op::Eq | crate::yir::Op::NotEq);
                        let concatenation = matches!(op, crate::yir::Op::Add);
                        // One side being a text is enough to make this a comparison by value, and a
                        // `+` with a text on either side joins two of them: the language has no
                        // other operation that mixes a text with a value that is not one, so the
                        // checker has already refused the mixed cases before this arm sees them.
                        if !(equality || concatenation) {
                            return Err(refusal(format!(
                                "`{op:?}` on a text this program read at run time, in `{}`: this back \
                                 end has no concatenation, and no comparison by value except equality",
                                function.name
                            )));
                        }
                        let Some(target) = slots.get(dst) else {
                            return Err(refusal(format!(
                                "a comparison in `{}` with nowhere to live",
                                function.name
                            )));
                        };
                        let (Some(left), Some(right)) = (slots.get(lhs), slots.get(rhs)) else {
                            return Err(refusal(format!(
                                "a comparison in `{}` of a value never computed",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*left)));
                        text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*right)));
                        if concatenation {
                            // Which routine a `+` on texts reaches is the analysis's decision, not
                            // this back end's: `in_place` says the text on the left is this
                            // instruction's own and its run ends here, so growing it cannot be seen
                            // by anything the program still holds. A join the analysis did not clear
                            // takes the copying one, which leaves both operands where they were.
                            let routine = if *in_place {
                                "yev_text_append"
                            } else {
                                "yev_text_concat"
                            };
                            text.push_str(&format!("    bl {routine}\n"));
                            text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*target)));
                            representations.insert(*dst, Representation::Text);
                            continue;
                        }
                        text.push_str("    bl yev_text_equal\n");
                        if matches!(op, crate::yir::Op::NotEq) {
                            // The routine answers 1 for equal, and this operation asks the other
                            // question: `cmp` and two moves rather than a logical negation, which
                            // this assembler does not write with an immediate.
                            let equal = format!("{}.textneq{}", entry(&function.name), slots[dst]);
                            let done =
                                format!("{}.textneq_done{}", entry(&function.name), slots[dst]);
                            text.push_str("    cmp x0, #0\n");
                            text.push_str(&format!("    b.eq {equal}\n"));
                            text.push_str("    mov x0, #0\n");
                            text.push_str(&format!("    b {done}\n"));
                            text.push_str(&format!("{equal}:\n"));
                            text.push_str("    mov x0, #1\n");
                            text.push_str(&format!("{done}:\n"));
                        }
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*target)));
                        representations.insert(*dst, Representation::Bool);
                        continue;
                    }
                    // A float operand takes the floating-point path, before any integer mnemonic is
                    // chosen: the arithmetic arm below picks add, sub or mul from the operation alone
                    // and stamps the result an integer, so a float reaching it would be multiplied as
                    // a bit pattern and answer a number that is not the value.
                    //
                    // The value is a bit pattern in an `x` register everywhere else in this back end
                    // and a number in a `d` register here, which is what `FMOV` between the two files
                    // is for. Both operands have to be floats: a mixed operation is one the language
                    // does not have, and the type checker refuses it before this arm sees it.
                    // Whether an operand is a float is a question about what a value is, so it is
                    // the type map's answer and not the representation map's: a float the
                    // representation map happened not to know would have taken the integer path and
                    // been added as a bit pattern.
                    let left_is_float = matches!(types[lhs.0 as usize], Type::F64);
                    let right_is_float = matches!(types[rhs.0 as usize], Type::F64);
                    if left_is_float || right_is_float {
                        if !(left_is_float && right_is_float) {
                            return Err(refusal(format!(
                                "`{op:?}` in `{}` with one float operand and one that is not: the \
                                 language has no mixed operation, and this back end does not write \
                                 one",
                                function.name
                            )));
                        }
                        text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*left)));
                        text.push_str("    fmov d0, x9\n");
                        text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(*right)));
                        // `d1` takes the right operand's bits. Measured wrong before this line said
                        // so: with `fmov d1, x9` both registers held the left value, so `1.0 / -0.0`
                        // divided one by one, answered 1, and a comparison against the left operand
                        // answered true - a wrong number that looks like a result.
                        text.push_str("    fmov d1, x10\n");
                        // The comparison's condition codes are not the integer arm's. After `FCMP`
                        // the flags are Z for equal, N for less, C for greater or unordered, and V
                        // for unordered - so `lt` (N != V) and `le` (Z or N != V) are TRUE for a pair
                        // that cannot be ordered, and `mi` (N) and `ls` (C == 0 or Z) are the two that
                        // are not. A NaN cannot be spelled today, and the codes are the ones a value
                        // the language cannot make would still have to answer for. There is no `Gt`
                        // or `Ge` case because the lowering writes `>` and `>=` as the `<` and `<=`
                        // they mean, by swapping the operands.
                        let condition = match op {
                            crate::yir::Op::Lt => Some("mi"),
                            crate::yir::Op::Le => Some("ls"),
                            crate::yir::Op::Eq => Some("eq"),
                            crate::yir::Op::NotEq => Some("ne"),
                            _ => None,
                        };
                        if let Some(condition) = condition {
                            let taken = format!("{}.fcmp{}", entry(&function.name), slots[dst]);
                            text.push_str("    fcmp d0, d1\n");
                            text.push_str("    mov x11, #0\n");
                            text.push_str(&format!("    b.{condition} {taken}\n"));
                            text.push_str("    b 1f\n");
                            text.push_str(&format!("{taken}:\n"));
                            text.push_str("    mov x11, #1\n");
                            text.push_str("1:\n");
                            text.push_str(&format!(
                                "    str x11, [sp, #{}]\n",
                                offset_of(slots[dst])
                            ));
                            representations.insert(*dst, Representation::Bool);
                            continue;
                        }
                        // `FDIV` does not trap: it answers an infinity or a NaN, so the guard is the
                        // only thing that stops the run, and it has to be a comparison of the value
                        // rather than of the bits. A bit test for zero lets `-0.0` through, whose bits
                        // are `0x8000000000000000` and which is zero by IEEE, and the interpreter
                        // stops on `1.0 / -0.0`.
                        let divide = format!("{}.fdiv{}", entry(&function.name), slots[dst]);
                        let mnemonic = match op {
                            crate::yir::Op::Add => "fadd d2, d0, d1",
                            crate::yir::Op::Sub => "fsub d2, d0, d1",
                            crate::yir::Op::Mul => "fmul d2, d0, d1",
                            crate::yir::Op::Div => {
                                text.push_str("    fcmp d1, #0\n");
                                text.push_str(&format!("    b.ne {divide}\n"));
                                text.push_str("    mov x0, #2\n");
                                text.push_str("    adr x1, yev_division\n");
                                text.push_str(&format!(
                                    "    mov x2, #{}\n",
                                    crate::native::DIVISION.len()
                                ));
                                text.push_str("    bl yev_write\n");
                                text.push_str("    mov x0, #1\n");
                                text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
                                text.push_str("    svc #0\n");
                                text.push_str(&format!("{divide}:\n"));
                                "fdiv d2, d0, d1"
                            }
                            other => {
                                return Err(refusal(format!(
                                    "the operation {other:?} on two floats in `{}`, which this \
                                     back end does not write",
                                    function.name
                                )))
                            }
                        };
                        text.push_str(&format!("    {mnemonic}\n"));
                        // A `Float64` holds finite values only (part 07 §7.1, YEV-TYPE-20): a result
                        // that leaves the range stops the run with the interpreter's sentence
                        // rather than answering an infinity. The test is a comparison with the two
                        // ends of the range, because this assembler has no logical operation to
                        // mask the exponent bits with - the x86-64 runtime masks them, and the
                        // answer is the same: greater than the largest finite value is `+inf`, and
                        // less than the smallest is `-inf`.
                        text.push_str(&format!(
                            "    {}\n",
                            mov_wide("x12", f64::MAX.to_bits() as usize)
                        ));
                        text.push_str("    fmov d3, x12\n");
                        text.push_str("    fcmp d2, d3\n");
                        text.push_str("    b.hi yev_float_range_stop\n");
                        text.push_str(&format!(
                            "    {}\n",
                            mov_wide("x12", (-f64::MAX).to_bits() as usize)
                        ));
                        text.push_str("    fmov d3, x12\n");
                        text.push_str("    fcmp d2, d3\n");
                        text.push_str("    b.lo yev_float_range_stop_neg\n");
                        text.push_str("    fmov x9, d2\n");
                        text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slots[dst])));
                        representations.insert(*dst, Representation::Float);
                        continue;
                    }
                    // A comparison of one slot is a comparison of the whole value only for a type
                    // that is one slot wide and holds its own value. A struct, a tuple, an enum, a
                    // list and an optional are more than that, and a text, a map and a set are
                    // compared above, so each of those is refused by name rather than answered from
                    // the first slot. The words are the reference's own - the same guard, on the
                    // same path, in `native.rs` - because two back ends that refused one program in
                    // two sentences would be two answers, and the corpus compares them.
                    if matches!(
                        op,
                        crate::yir::Op::Eq
                            | crate::yir::Op::NotEq
                            | crate::yir::Op::Lt
                            | crate::yir::Op::Le
                    ) && !matches!(types[lhs.0 as usize], Type::I64 | Type::Bool | Type::F64)
                    {
                        return Err(refusal(format!(
                            "`{}` on a `{}` in a native build is not compiled to machine code yet: \
                             a comparison of one slot is not a comparison of that value, so it is \
                             refused rather than answered from the first slot",
                            op.written(),
                            types[lhs.0 as usize].written()
                        )));
                    }
                    // A value whose kind is unknown is one this back end has no representation for.
                    // Adding or comparing one answers a number that is not what the program asked
                    // for, so it is refused here rather than emitted.
                    if !representations.contains_key(lhs) || !representations.contains_key(rhs) {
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
                        representations.insert(*dst, Representation::Bool);
                        continue;
                    }
                    // An integer operation that leaves the range stops the run, as the interpreter
                    // does (part 17 §17.4): the x86-64 back end reads the overflow flag after the
                    // instruction, and this one has no flag to read unless the instruction sets it,
                    // so `add` and `sub` are written as `ADDS` and `SUBS` and the guard is `B.VS`.
                    // A wrong answer here is worse than a refusal - the program prints a wrapped
                    // number and keeps going - which is how this was found: a corpus case that
                    // overflows inside a loop that cannot leave ran forever on this target and
                    // stopped at `YEV4078` on the other two paths.
                    let mnemonic = match op {
                        crate::yir::Op::Add => "adds",
                        crate::yir::Op::Sub => "subs",
                        crate::yir::Op::Mul => "mul",
                        crate::yir::Op::Div => "sdiv",
                        crate::yir::Op::Rem => "sdiv",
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
                    match op {
                        // `MUL` is `MADD` into the zero register, which sets no flags, so the
                        // product's high half is computed separately: a product that fits has a
                        // high half that is its low half's sign and nothing else.
                        crate::yir::Op::Mul => {
                            let negative =
                                format!("{}.mulneg{}", entry(&function.name), slots[dst]);
                            let carried = format!("{}.mulok{}", entry(&function.name), slots[dst]);
                            // The high half is taken BEFORE the product is written, because the
                            // product lands in `x9` - the same register the operand is in. Measured
                            // wrong the other way round: the guard compared the high half of the
                            // product with itself, answered "fits", and a program whose product left
                            // the range printed `0` and exited 0 where the interpreter stopped.
                            text.push_str("    smulh x11, x9, x10\n");
                            text.push_str("    mul x9, x9, x10\n");
                            text.push_str("    cmp x9, #0\n");
                            text.push_str(&format!("    b.mi {negative}\n"));
                            text.push_str("    cmp x11, #0\n");
                            text.push_str("    b.ne yev_overflow_stop\n");
                            text.push_str(&format!("    b {carried}\n"));
                            text.push_str(&format!("{negative}:\n"));
                            // `-1` is not an immediate this assembler writes, so the test is
                            // `high + 1 == 0`: the high half of a product that fits is `0` for a
                            // positive one and `-1` for a negative one, and only those.
                            text.push_str("    add x12, x11, #1\n");
                            text.push_str("    cmp x12, #0\n");
                            text.push_str("    b.ne yev_overflow_stop\n");
                            text.push_str(&format!("{carried}:\n"));
                        }
                        // `SDIV` traps on nothing: a zero divisor is undefined and the smallest
                        // `Int64` over `-1` leaves the range, so both are guarded before it, the
                        // way the x86-64 runtime guards `idiv` (part 07 §7.1, part 17 §17.4).
                        crate::yir::Op::Div => {
                            let divide = format!("{}.divide{}", entry(&function.name), slots[dst]);
                            text.push_str("    cmp x10, #0\n");
                            text.push_str("    b.eq yev_division_stop\n");
                            text.push_str(&format!("    {}\n", mov_wide("x12", i64::MIN as usize)));
                            text.push_str("    cmp x9, x12\n");
                            text.push_str(&format!("    b.ne {divide}\n"));
                            text.push_str("    add x12, x10, #1\n");
                            text.push_str("    cmp x12, #0\n");
                            text.push_str("    b.eq yev_overflow_stop\n");
                            text.push_str(&format!("{divide}:\n"));
                            text.push_str("    sdiv x9, x9, x10\n");
                        }
                        // A remainder by `-1` answers `0` for every dividend: the quotient would
                        // leave the range and a remainder is not a quotient, so the division is
                        // skipped rather than the quotient guarded (part 07 §7.1,
                        // `docs/spec/16-compiler-and-ir.md:128-134`). `-1` is not an immediate this
                        // assembler writes, so the test is `divisor + 1 == 0`, the way the product
                        // guard above tests it. `msub` answers `xA - xN * xM`, which is the
                        // remainder `sdiv` did not keep (part 17 §17.4).
                        crate::yir::Op::Rem => {
                            let divide =
                                format!("{}.remainder{}", entry(&function.name), slots[dst]);
                            let done =
                                format!("{}.remainder_done{}", entry(&function.name), slots[dst]);
                            text.push_str("    cmp x10, #0\n");
                            text.push_str("    b.eq yev_remainder_by_zero_stop\n");
                            text.push_str("    add x12, x10, #1\n");
                            text.push_str("    cmp x12, #0\n");
                            text.push_str(&format!("    b.ne {divide}\n"));
                            text.push_str("    mov x9, #0\n");
                            text.push_str(&format!("    b {done}\n"));
                            text.push_str(&format!("{divide}:\n"));
                            text.push_str("    sdiv x11, x9, x10\n");
                            text.push_str("    msub x9, x11, x10, x9\n");
                            text.push_str(&format!("{done}:\n"));
                        }
                        _ => {
                            text.push_str(&format!("    {mnemonic} x9, x9, x10\n"));
                            text.push_str("    b.vs yev_overflow_stop\n");
                        }
                    }
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(slots[dst])));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::Join { value } => {
                    // `join` runs the queue until the task this handle names has finished, and 0
                    // drains everything, which is what the end of the run asks for (part 13 §13.4).
                    let Some(slot) = slots.get(value).copied() else {
                        return Err(refusal(format!(
                            "a join in `{}` of a task never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(slot)));
                    text.push_str("    bl yev_drain\n");
                }
                Inst::Spawn {
                    dst,
                    function: started,
                    ..
                } => {
                    // A task queued here, not run here: `spawn` answers the identity it was given and
                    // the child waits until a `join` drains the queue or the run ends (part 13
                    // §13.4). The queue holds the site of the function to run and, per identity, a
                    // flag and the task that spawned it.
                    //
                    // The identity is the queue's tail after this spawn, and the tail is the number
                    // of tasks the run has started: the program itself is 0 and no task is given
                    // that identity. The room is checked first, against the tail the identity comes
                    // from, so the refusal names the spawn it refused and not the one before it.
                    let sites = crate::native::spawnable(module);
                    let Some(site) = sites.iter().position(|name| name == started) else {
                        return Err(refusal(format!(
                            "a spawn in `{}` of `{started}`, which is not a function this run can \
                             start",
                            function.name
                        )));
                    };
                    let Some(slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a spawn in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    text.push_str("    adr x9, yev_task_tail\n");
                    text.push_str("    ldr x10, [x9]\n");
                    // The room is loaded rather than compared as an immediate: four thousand and
                    // ninety-six does not fit the twelve bits a comparison carries.
                    text.push_str(&format!("    mov x13, #{}\n", crate::native::TASKS));
                    text.push_str("    cmp x10, x13\n");
                    text.push_str("    b.hs yev_task_no_room\n");
                    text.push_str("    add x11, x10, #1\n");
                    text.push_str("    str x11, [x9]\n");
                    // The site is written at the entry's own index, which is the tail before the
                    // increment; `done` and `parent` are written at the identity, which is the tail
                    // after it. The drain reads the site at the head it takes and sets `done` at
                    // the identity it ran in, so the two agree only if this is exactly the split:
                    // the site is the queue's index and the other two are one more than it, which
                    // is why the tables are `TASKS + 1` long.
                    text.push_str("    mov x14, #8\n");
                    text.push_str("    mul x15, x10, x14\n");
                    text.push_str("    adr x12, yev_task_site\n");
                    text.push_str("    add x12, x12, x15\n");
                    text.push_str(&format!("    mov x13, #{site}\n"));
                    text.push_str("    str x13, [x12]\n");
                    text.push_str("    mov x14, #8\n");
                    text.push_str("    mul x15, x11, x14\n");
                    text.push_str("    adr x12, yev_task_done\n");
                    text.push_str("    add x12, x12, x15\n");
                    text.push_str("    mov x13, #0\n");
                    text.push_str("    str x13, [x12]\n");
                    text.push_str("    adr x12, yev_task_parent\n");
                    text.push_str("    add x12, x12, x15\n");
                    text.push_str("    adr x13, yev_task\n");
                    text.push_str("    ldr x13, [x13]\n");
                    text.push_str("    str x13, [x12]\n");
                    text.push_str(&format!("    str x11, [sp, #{}]\n", offset_of(slot)));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::Call {
                    dst,
                    function: callee,
                    args,
                    ..
                } => {
                    if args.len() > 7 {
                        return Err(refusal(format!(
                            "a call of `{callee}` with {} arguments: this back end passes the \
                             first seven in registers, the eighth register being the block one, \
                             and the rest on the stack, which it does not write yet",
                            args.len()
                        )));
                    }
                    // A wide result is written into the caller's own slots, and the pointer to
                    // them is the first argument register: the callee's `Return` copies through it,
                    // so what comes back is the value and not a handle to it.
                    let wide_result = results
                        .get(callee)
                        .map(|ty| crate::native::slots_of(module, ty))
                        .unwrap_or(1);
                    // The block register first, zero because this call names its callee and there
                    // is no closure behind it: a body that captures reads its block from here, and
                    // a body that does not never looks at it.
                    text.push_str("    mov x0, #0\n");
                    let mut register = 1usize;
                    if wide_result > 1 {
                        let Some(slot) = slots.get(dst) else {
                            return Err(refusal(format!(
                                "a call in `{}` whose result has nowhere to live",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    add x1, sp, #{}\n", offset_of(*slot)));
                        register = 2;
                    }
                    for argument in args.iter() {
                        let Some(slot) = slots.get(argument) else {
                            return Err(refusal(format!(
                                "a call passing a value `{}` never computed",
                                function.name
                            )));
                        };
                        if register >= 8 {
                            return Err(refusal(format!(
                                "a call of `{callee}` in `{}` with more than eight argument \
                                 registers used: the ninth argument is passed on the stack, which \
                                 this back end does not write yet",
                                function.name
                            )));
                        }
                        if crate::native::slots_of(module, &types[argument.0 as usize]) > 1 {
                            // A wide argument is passed as the address of the value's slots, which
                            // is what the callee's `Param` copies out of.
                            text.push_str(&format!(
                                "    add x{register}, sp, #{}\n",
                                offset_of(*slot)
                            ));
                        } else {
                            text.push_str(&format!(
                                "    ldr x{register}, [sp, #{}]\n",
                                offset_of(*slot)
                            ));
                        }
                        register += 1;
                    }
                    text.push_str(&format!("    bl {}\n", entry(callee)));
                    if wide_result > 1 {
                        // The callee wrote its result into this frame's slots, so what they hold is
                        // the callee's own result type: a tuple is a tuple, a struct is a struct.
                        let wide = match results.get(callee) {
                            Some(Type::Tuple(_)) => Representation::Tuple,
                            _ => Representation::Struct,
                        };
                        representations.insert(*dst, wide);
                        continue;
                    }
                    if let Some(slot) = slots.get(dst) {
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*slot)));
                        // The result's kind is the callee's result type. A text result is left
                        // without a kind for the same reason a text parameter is: the callee answers
                        // an address and not the length, so anything that reads it is refused by
                        // name instead of reading eight bytes that are not a count.
                        match results.get(callee) {
                            Some(Type::I64) => {
                                representations.insert(*dst, Representation::Int);
                            }
                            Some(Type::Bool) => {
                                representations.insert(*dst, Representation::Bool);
                            }
                            // The callee answers a text's pointer, and the length is in the eight
                            // bytes before it, so the result is the same shape a parameter is.
                            Some(Type::String) => {
                                representations.insert(*dst, Representation::Text);
                            }
                            Some(Type::F64) => {
                                representations.insert(*dst, Representation::Float);
                            }
                            // A tuple that takes one slot comes back the way a number does, and it
                            // is still a tuple.
                            Some(Type::Tuple(_)) => {
                                representations.insert(*dst, Representation::Tuple);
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
                    // Every kind the type map answers has its representation recorded here, and a
                    // kind this back end has none for is refused by name: a list that goes round a
                    // loop is a phi, and leaving its slot unrecorded is what stopped a program that
                    // pushes in a `while` at the copy that reads it.
                    match representation_of(ty) {
                        Some(kind) => {
                            representations.insert(*dst, kind);
                        }
                        None => {
                            if !matches!(ty, Type::Unit) {
                                return Err(refusal(format!(
                                    "a `{}` in `{}` crossing a block boundary: this back end has no \
                                     representation for one yet",
                                    ty.written(),
                                    function.name
                                )));
                            }
                        }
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
                    let Some(kind) = representations.get(value).cloned() else {
                        return Err(refusal(format!(
                            "a copy in `{}` of a `{}` whose kind this back end does not know: the \
                             value has a slot and nothing that says what it holds",
                            function.name,
                            types[value.0 as usize].written()
                        )));
                    };
                    // A wide value is every one of its slots: copying one would leave the rest
                    // holding whatever the next value wrote, which is the defect the struct layout
                    // test exists to catch.
                    let width = crate::native::slots_of(module, &types[value.0 as usize]);
                    for step in 0..width {
                        text.push_str(&format!(
                            "    ldr x9, [sp, #{}]\n",
                            offset_of(*source + step)
                        ));
                        text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*slot + step)));
                    }
                    representations.insert(*dst, kind);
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
                    representations.insert(*dst, Representation::Text);
                }
                Inst::Open { dst, path, create } => {
                    // A path is a text, and a text is a pointer with its length in front of it -
                    // whether it was a literal or something the program read or was passed. Both
                    // shapes are the same now, so both are accepted here.
                    let (path_pointer, path_length) = match representations.get(path) {
                        Some(Representation::Str { label, length }) => (
                            format!("    adr x0, {label}\n    add x0, x0, #8\n"),
                            format!("    mov x1, #{length}\n"),
                        ),
                        Some(Representation::Text) => {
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
                    representations.insert(*dst, Representation::Int);
                }
                Inst::WriteText { file, text: value } => {
                    if let Some(slot) = slots.get(file) {
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*slot)));
                        text.push_str("    bl yev_write_check\n");
                    }
                    // A text the program read at run time is written the way it is printed: the
                    // pointer is in the slot and the count is in the eight bytes before the bytes.
                    if let (Some(file_slot), Some(Representation::Text)) =
                        (slots.get(file), representations.get(value))
                    {
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*file_slot)));
                        let value_slot = slots[value];
                        text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(value_slot)));
                        text.push_str("    sub x3, x1, #8\n");
                        text.push_str("    ldr x2, [x3]\n");
                        text.push_str("    bl yev_write\n");
                        continue;
                    }
                    let (Some(file_slot), Some(Representation::Str { label, length })) =
                        (slots.get(file), representations.get(value).cloned())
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
                Inst::WriteBytes { file, bytes } => {
                    // A list's run is its length and then eight bytes an element, so the routine
                    // reads the length from the run's start and the elements from its body: the
                    // descriptor is in `x0` and the list in `x1`, which is the order the x86-64
                    // back end passes the same two.
                    let (Some(file_slot), Some(bytes_slot), Some(Representation::List)) = (
                        slots.get(file),
                        slots.get(bytes),
                        representations.get(bytes),
                    ) else {
                        return Err(refusal(format!(
                            "a write of bytes in `{}` that is not a list this back end made, \
                             or a file it never opened",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*file_slot)));
                    text.push_str("    bl yev_write_check\n");
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*file_slot)));
                    text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*bytes_slot)));
                    text.push_str("    bl yev_write_bytes\n");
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
                    // `print` writes its values, one space between them and a line end after the
                    // last: that is what part 16 says the instruction does, what the interpreter
                    // writes, and what the x86-64 runtime writes. A back end that printed one value
                    // or separated them with a comma would pass any test that printed a single
                    // value and be wrong for every program that prints more. The line end is written
                    // after the loop rather than by any value, so an empty `print()` writes it alone.
                    for (position, value) in values.iter().enumerate() {
                        if position > 0 {
                            text.push_str("    adr x1, yev_space\n");
                            text.push_str("    mov x2, #1\n");
                            text.push_str("    mov x0, #1\n");
                            text.push_str("    bl yev_write\n");
                        }
                        let Some(slot) = slots.get(value) else {
                            return Err(refusal(format!(
                                "a print of a value `{}` never computed",
                                function.name
                            )));
                        };
                        match representations.get(value) {
                            Some(Representation::Int) => {
                                text.push_str(&format!(
                                    "    ldr x0, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                                text.push_str("    bl yev_print_i64\n");
                            }
                            Some(Representation::Text) => {
                                text.push_str(&format!(
                                    "    ldr x1, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                                text.push_str("    sub x3, x1, #8\n");
                                text.push_str("    ldr x2, [x3]\n");
                                text.push_str("    mov x0, #1\n");
                                text.push_str("    bl yev_write\n");
                            }
                            // A list prints as the interpreter prints one: the values in order,
                            // between brackets, separated by `", "`. This back end writes that
                            // form for a list of `Int64`, which is the element type the checker's
                            // `YEV3023` allows a program to print, and refuses any other element
                            // type by name rather than writing something that is not the form the
                            // interpreter answers.
                            Some(Representation::List) => {
                                let element = match &types[value.0 as usize] {
                                    Type::List(element) => (**element).clone(),
                                    other => other.clone(),
                                };
                                if element != Type::I64 {
                                    return Err(refusal(format!(
                                        "a print of a list of `{}` in `{}`: this back end writes \
                                         the text form of a list of Int64 and of no other element \
                                         type yet",
                                        element.written(),
                                        function.name
                                    )));
                                }
                                text.push_str(&format!(
                                    "    ldr x0, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                                text.push_str("    bl yev_print_list_i64\n");
                            }
                            // A struct has no text form: the checker refuses a print of one
                            // before this back end sees the program, and the arm refuses rather
                            // than writing its first field as if it were the value.
                            Some(Representation::Function) => {
                                return Err(refusal(format!(
                                    "a print of a function value in `{}`, which the checker \
                                     refuses before this back end sees the program",
                                    function.name
                                )))
                            }
                            Some(Representation::Struct) => {
                                return Err(refusal(format!(
                                    "a print of a struct in `{}`, which the checker refuses \
                                     before this back end sees the program",
                                    function.name
                                )))
                            }
                            // A tuple is printed by its positions, not as a whole: this back end
                            // writes no text form for one, so a print of the tuple itself is
                            // refused by name rather than writing its first element.
                            Some(Representation::Tuple) => {
                                return Err(refusal(format!(
                                    "a print of a tuple in `{}`: this back end writes a tuple's \
                                     positions, and has no text form for the tuple itself",
                                    function.name
                                )))
                            }
                            // The checker refuses a print of a set before this back end sees the
                            // program (`YEV3023`), and this back end has no text form for one
                            // either: the arm exists so the match is exhaustive, and it says both
                            // things rather than printing a handle.
                            Some(Representation::Set) => {
                                return Err(refusal(format!(
                                    "a print of a set in `{}`: the checker refuses this before \
                                     the back end sees the program, and this back end has no text \
                                     form for a set either",
                                    function.name
                                )))
                            }
                            // The same two facts as a set: the checker refuses a print of a map
                            // (`YEV3023`), and this back end has no text form for one either.
                            Some(Representation::Map) => {
                                return Err(refusal(format!(
                                    "a print of a map in `{}`: the checker refuses this before \
                                     the back end sees the program, and this back end has no text \
                                     form for a map either",
                                    function.name
                                )))
                            }
                            Some(Representation::Float) => {
                                text.push_str(&format!(
                                    "    ldr x0, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                                text.push_str("    bl yev_float_text\n");
                                text.push_str("    mov x2, x1\n");
                                text.push_str("    mov x1, x0\n");
                                text.push_str("    mov x0, #1\n");
                                text.push_str("    bl yev_write\n");
                            }
                            Some(Representation::Bool) => {
                                text.push_str(&format!(
                                    "    ldr x0, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                                text.push_str("    bl yev_print_bool\n");
                            }
                            Some(Representation::Str { label, length }) => {
                                let (label, length) = (label.clone(), *length);
                                text.push_str(&format!("    adr x1, {label}\n"));
                                text.push_str("    add x1, x1, #8\n");
                                text.push_str(&format!("    mov x2, #{length}\n"));
                                text.push_str("    mov x0, #1\n");
                                text.push_str("    bl yev_write\n");
                            }
                            None => {
                                return Err(refusal(format!(
                                    "a print of a value whose kind this back end does not know, \
                                     in `{}`",
                                    function.name
                                )))
                            }
                        }
                    }
                    text.push_str("    adr x1, yev_line_end\n");
                    text.push_str("    mov x2, #1\n");
                    text.push_str("    mov x0, #1\n");
                    text.push_str("    bl yev_write\n");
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
                Inst::Trap { reason } => {
                    // A trap is a path the source says the program does not take, so the stop is
                    // written where it would be reached and says so in the module's words, which are
                    // the reference's own sentence for it (part 12 §12.8).
                    let index = crate::native::trap_index(function, reason);
                    let label = format!("yev_trap_{}_{}", entry(&function.name), index);
                    let sentence = crate::native::trap_message(function, reason);
                    text.push_str("    mov x0, #2\n");
                    // A string's label points at its length word and the bytes follow it.
                    text.push_str(&format!("    adr x1, {label}\n"));
                    text.push_str("    add x1, x1, #8\n");
                    text.push_str(&format!("    mov x2, #{}\n", sentence.len()));
                    text.push_str("    bl yev_write\n");
                    text.push_str("    mov x0, #1\n");
                    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
                    text.push_str("    svc #0\n");
                }
                Inst::Panic {
                    message, assertion, ..
                } => {
                    // The report is the head and then the sentence the lowering built, which is a
                    // text: a pointer with its length in front of it. The interpreter writes the
                    // calls in progress after it; this arm carries no line table, which is the same
                    // fact that makes a debug build refused here, so the frames are not written and
                    // the commit says so.
                    let Some(slot) = slots.get(message) else {
                        return Err(refusal(format!(
                            "a panic in `{}` of a message `{}` never computed",
                            function.name, message.0
                        )));
                    };
                    let head = if *assertion {
                        "yev_panic_head_assert"
                    } else {
                        "yev_panic_head"
                    };
                    text.push_str("    mov x0, #2\n");
                    text.push_str(&format!("    adr x1, {head}\n"));
                    text.push_str("    add x1, x1, #8\n");
                    text.push_str(&format!(
                        "    mov x2, #{}\n",
                        crate::native::panic_head(*assertion).len()
                    ));
                    text.push_str("    bl yev_write\n");
                    text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*slot)));
                    text.push_str("    sub x9, x1, #8\n");
                    text.push_str("    ldr x2, [x9]\n");
                    text.push_str("    mov x0, #2\n");
                    text.push_str("    bl yev_write\n");
                    // A report from inside a task names the task and the one that spawned it
                    // (part 13 §13.4.6). The program itself is identity 0 and writes nothing, so a
                    // failure at the top level reads as it did before tasks existed.
                    text.push_str("    bl yev_task_report\n");
                    text.push_str("    mov x0, #2\n");
                    text.push_str("    adr x1, yev_panic_end\n");
                    text.push_str("    add x1, x1, #8\n");
                    text.push_str("    mov x2, #1\n");
                    text.push_str("    bl yev_write\n");
                    // The interpreter and the x86-64 runtime write the location and the calls in
                    // progress after this sentence - " (at `check`, line 7)", the line of the CALL,
                    // not of the `panic` - and this arm writes neither: both need a line table,
                    // which is the same fact that makes a debug build refused here. Measured while
                    // writing this: the panic's own line is 3 in the program below and the
                    // reference says 7, so writing the line this arm has would be a wrong number
                    // rather than a missing one, and a missing sentence is the honest one until the
                    // table exists.
                    text.push_str("    mov x0, #1\n");
                    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
                    text.push_str("    svc #0\n");
                }
                Inst::Func { dst, name, .. } => {
                    // A function value is a block of its own, the same shape the reference builds:
                    // the address to call at the first word, the name a report prints at the second,
                    // that name's length at the third, and a zero where the captures go - none here,
                    // because this is a function and not a closure. The address is `adr`, which
                    // reaches a symbol in this object; the distance from the instruction to any
                    // function is bounded by the object's size and not by the heap's, which is what
                    // Q-23 is about.
                    let Some(slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a function value in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let label = format!("yev_function_name_{}", entry(name));
                    let written = crate::link::written_name(name);
                    text.push_str("    mov x0, #32\n");
                    text.push_str("    bl yev_alloc\n");
                    text.push_str(&format!("    adr x9, {}\n", entry(name)));
                    text.push_str("    str x9, [x0]\n");
                    text.push_str(&format!("    adr x9, {label}\n"));
                    text.push_str("    add x9, x9, #8\n");
                    text.push_str("    str x9, [x0, #8]\n");
                    text.push_str(&format!("    {}\n", mov_wide("x9", written.len())));
                    text.push_str("    str x9, [x0, #16]\n");
                    text.push_str("    mov x9, #0\n");
                    text.push_str("    str x9, [x0, #24]\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(slot)));
                    representations.insert(*dst, Representation::Function);
                }
                Inst::CallValue {
                    dst,
                    ty,
                    callee,
                    args,
                    ..
                } => {
                    // A call through a value: the block's first word is the address, so the call is
                    // a branch through a register. The callee's prologue counts the depth as any
                    // function's does, and it returns to this `blr` because the address came from
                    // `x30`'s own save. A closure carries captured slots after the count and this
                    // back end does not push them yet, so a callee that has any is refused rather
                    // than called with its captures missing.
                    let Some(callee_slot) = slots.get(callee).copied() else {
                        return Err(refusal(format!(
                            "a call through a value `{}` never computed",
                            callee.0
                        )));
                    };
                    // The block is the hidden first parameter, always, whether the value behind it
                    // is a closure with captures or a plain function with none: the block says which
                    // it is in its fourth word, and a body that captures reads its captures from
                    // there while a body that does not never looks at the register. One convention
                    // for both is what lets a value that arrived as a parameter be called at all,
                    // since the caller of a higher-order function cannot see which of the two it
                    // will be handed.
                    // A wide result is written into the caller's own slots, so the pointer to them
                    // is the second register: the block took the first. The callee's `Return` copies
                    // through it, which is the same shape a named call has.
                    let wide_result = crate::native::slots_of(module, ty);
                    let Some(dst_slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a call through a value in `{}` with nowhere to put its answer",
                            function.name
                        )));
                    };
                    let mut base = 1usize;
                    if wide_result > 1 {
                        text.push_str(&format!("    add x1, sp, #{}\n", offset_of(dst_slot)));
                        base = 2;
                    }
                    for (index, argument) in args.iter().enumerate() {
                        if index + base >= 8 {
                            return Err(refusal(format!(
                                "a call through a value in `{}` with more than {} arguments: the \
                                 next is passed on the stack, which this back end does not write \
                                 yet",
                                function.name,
                                8 - base
                            )));
                        }
                        let Some(slot) = slots.get(argument) else {
                            return Err(refusal(format!(
                                "a call through a value in `{}` passing a value `{}` never computed",
                                function.name, argument.0
                            )));
                        };
                        text.push_str(&format!(
                            "    ldr x{}, [sp, #{}]\n",
                            index + base,
                            offset_of(*slot)
                        ));
                    }
                    text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(callee_slot)));
                    // The block itself, ahead of the arguments: the callee's prologue copies the
                    // captures it holds into its own parameter slots, and a callee with none ignores
                    // the register.
                    text.push_str("    mov x0, x10\n");
                    text.push_str("    ldr x9, [x10]\n");
                    text.push_str("    blr x9\n");
                    if wide_result > 1 {
                        // The callee wrote through the pointer it was given; what comes back in
                        // `x0` is not the value.
                        representations.insert(*dst, Representation::Struct);
                        continue;
                    }
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(dst_slot)));
                    match representation_of(ty) {
                        Some(kind) => {
                            representations.insert(*dst, kind);
                        }
                        None => {
                            if !matches!(ty, Type::Unit) {
                                return Err(refusal(format!(
                                    "a call through a value in `{}` answering a `{}`: this back end \
                                     has no representation for one yet",
                                    function.name,
                                    ty.written()
                                )));
                            }
                        }
                    }
                }
                Inst::Closure {
                    dst,
                    name,
                    captures,
                    ..
                } => {
                    // An anonymous function is the same block as a function value with its captured
                    // slots after the count: the fourth word says how many there are and the slots
                    // follow it, which is what a call through the value pushes before it branches.
                    // A capture that takes more than one slot is refused by name rather than
                    // written as its first slot, because the callee would read the rest of it as
                    // the next capture.
                    let Some(slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "an anonymous function in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    // A closure's captures are written into its block, but a call through the value
                    // does not pass them to the callee yet - the lifted body reads them as its first
                    // parameters, and this back end passes parameters in registers it cannot fill
                    // from a count it only knows at run time. So a closure that captures anything is
                    // refused by name rather than built and answered with whatever the callee's
                    // first register happened to hold: measured, a capturing closure printed a
                    // pointer where the program asked for a number.
                    for capture in captures {
                        if crate::native::slots_of(module, &types[capture.0 as usize]) > 1 {
                            return Err(refusal(format!(
                                "an anonymous function in `{}` that captures a value taking more \
                                 than one slot: this back end captures one slot per name, and this \
                                 one takes more",
                                function.name
                            )));
                        }
                    }
                    let label = format!("yev_function_name_{}", entry(name));
                    let written = crate::link::written_name(name);
                    text.push_str(&format!(
                        "    {}\n",
                        mov_wide("x0", 32 + 8 * captures.len())
                    ));
                    text.push_str("    bl yev_alloc\n");
                    text.push_str(&format!("    adr x9, {}\n", entry(name)));
                    text.push_str("    str x9, [x0]\n");
                    text.push_str(&format!("    adr x9, {label}\n"));
                    text.push_str("    add x9, x9, #8\n");
                    text.push_str("    str x9, [x0, #8]\n");
                    text.push_str(&format!("    {}\n", mov_wide("x9", written.len())));
                    text.push_str("    str x9, [x0, #16]\n");
                    text.push_str(&format!("    {}\n", mov_wide("x9", captures.len())));
                    text.push_str("    str x9, [x0, #24]\n");
                    for (index, capture) in captures.iter().enumerate() {
                        let Some(source) = slots.get(capture) else {
                            return Err(refusal(format!(
                                "an anonymous function in `{}` capturing a value `{}` never \
                                 computed",
                                function.name, capture.0
                            )));
                        };
                        text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*source)));
                        text.push_str(&format!("    str x9, [x0, #{}]\n", 32 + 8 * index));
                    }
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(slot)));
                    representations.insert(*dst, Representation::Function);
                }
                Inst::Build { dst, name, fields } => {
                    // A struct is its fields in the declaration's order, one slot each, and the
                    // value's own slot is the first of them: field `i` is the slot at `dst + i`, so a
                    // read of it is an offset and not a search. There is no block and no header -
                    // the arena is not touched - because a struct on this target is its slots and
                    // nothing else, the same shape a text's block has after the sizing change.
                    let Some(definition) = module.structs.iter().find(|other| &other.name == name)
                    else {
                        return Err(refusal(format!(
                            "a struct `{name}` in `{}` that the module does not declare",
                            function.name
                        )));
                    };
                    // Every field takes the slots its type needs, so the layout is a running sum
                    // of widths and a struct inside a struct is laid out the way a struct of
                    // integers is: the defect this replaces wrote the first slot of a wide field and
                    // left the rest holding whatever the next value wrote.
                    if fields.len() != definition.fields.len() {
                        return Err(refusal(format!(
                            "a struct `{name}` in `{}` built with {} values where its declaration \
                             names {}",
                            function.name,
                            fields.len(),
                            definition.fields.len()
                        )));
                    }
                    let Some(base) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a struct in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let declared: Vec<Type> =
                        definition.fields.iter().map(|(_, ty)| ty.clone()).collect();
                    for (index, value) in fields.iter().enumerate() {
                        let Some(slot) = slots.get(value).copied() else {
                            return Err(refusal(format!(
                                "a struct in `{}` built from a value `{}` never computed",
                                function.name, value.0
                            )));
                        };
                        let at = field_offset(module, &declared, index);
                        let width = crate::native::slots_of(module, &declared[index]);
                        for step in 0..width {
                            text.push_str(&format!(
                                "    ldr x2, [sp, #{}]\n",
                                offset_of(slot + step)
                            ));
                            text.push_str(&format!(
                                "    str x2, [sp, #{}]\n",
                                offset_of(base + at + step)
                            ));
                        }
                    }
                    representations.insert(*dst, Representation::Struct);
                }
                Inst::Range { dst, from, to } => {
                    // The two bounds in the slots after the value's own, so a second walk reads them
                    // again rather than consuming them (part 07 §7.2).
                    let (Some(base), Some(start), Some(stop)) = (
                        slots.get(dst).copied(),
                        slots.get(from).copied(),
                        slots.get(to).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a range in `{}` whose bounds or answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(start)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(base + 1)));
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(stop)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(base + 2)));
                }
                Inst::RangeFrom { dst, value } => {
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a range's start in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(base + 1)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::RangeTo { dst, value } => {
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a range's end in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(base + 2)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::Tuple { dst, values } => {
                    // The elements in the tuple's own slots, in order and each taking the slots its
                    // type needs, so a position read is a load and a tuple inside a tuple reads as
                    // two positions (part 07 §7.2). The type map says how wide each element is.
                    let Some(base) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a tuple in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let mut offset = 0usize;
                    for value in values.iter() {
                        let Some(source) = slots.get(value).copied() else {
                            return Err(refusal(format!(
                                "a tuple in `{}` built from a value `{}` never computed",
                                function.name, value.0
                            )));
                        };
                        let size = crate::native::slots_of(module, &types[value.0 as usize]);
                        for step in 0..size {
                            text.push_str(&format!(
                                "    ldr x9, [sp, #{}]\n",
                                offset_of(source + step)
                            ));
                            text.push_str(&format!(
                                "    str x9, [sp, #{}]\n",
                                offset_of(base + 1 + offset + step)
                            ));
                        }
                        offset += size;
                    }
                    // A tuple is a representation this back end has: `slots_of` sizes it, a
                    // position reads one, and a copy of one is a copy of every slot. It was this
                    // arm that never said so, and the sentence a copy of a tuple was refused with -
                    // that the value has "nothing that says what it holds" - was false: the kind
                    // was missing from this list, not from the back end. Measured on 84ca906,
                    // `let pair = (1, "two"); print(pair.0);` was refused with that sentence.
                    representations.insert(*dst, Representation::Tuple);
                }
                Inst::Element { dst, value, index } => {
                    // A position is the slot after the tuple's own, at the offset the elements
                    // before it take, and it is as wide as its own type says.
                    let Type::Tuple(elements) = types[value.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a position in `{}` of a value whose type is `{}`, which is not a tuple",
                            function.name,
                            types[value.0 as usize].written()
                        )));
                    };
                    let Some(element) = elements.get(*index).cloned() else {
                        return Err(refusal(format!(
                            "position {} of a tuple of {} in `{}`",
                            index,
                            elements.len(),
                            function.name
                        )));
                    };
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a position in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    let offset: usize = elements[..*index]
                        .iter()
                        .map(|element| crate::native::slots_of(module, element))
                        .sum();
                    let size = crate::native::slots_of(module, &element);
                    for step in 0..size {
                        text.push_str(&format!(
                            "    ldr x9, [sp, #{}]\n",
                            offset_of(base + 1 + offset + step)
                        ));
                        text.push_str(&format!(
                            "    str x9, [sp, #{}]\n",
                            offset_of(target + step)
                        ));
                    }
                    // Every element type is answered here by name. The types below that have no
                    // entry are the ones this arm cannot say what the copied slots hold, and a
                    // position of one of those is refused rather than left to a default: a caller
                    // asking what its value is gets an answer or an error, never silence.
                    let representation = match &element {
                        Type::I64 => Representation::Int,
                        Type::Bool => Representation::Bool,
                        Type::F64 => Representation::Float,
                        Type::String => Representation::Text,
                        Type::Struct(_) => Representation::Struct,
                        Type::Tuple(_) => Representation::Tuple,
                        Type::List(_) => Representation::List,
                        Type::Function(_, _) => Representation::Function,
                        Type::File => Representation::Int,
                        Type::Unit
                        | Type::Enum(_)
                        | Type::Optional(_)
                        | Type::Range
                        | Type::Map(_, _)
                        | Type::Set(_)
                        | Type::Task(_) => {
                            return Err(refusal(format!(
                                "a position in `{}` whose element type is `{}`, which this arm \
                                 cannot say what the copied slots hold",
                                function.name,
                                element.written()
                            )));
                        }
                    };
                    representations.insert(*dst, representation);
                }
                Inst::Some { dst, value } => {
                    // One at the value's own slot, which is the tag, and the value's slots after it.
                    // A value that takes more than one slot is copied whole, so an optional of a
                    // struct is laid out the way the reference lays it out.
                    let (Some(base), Some(source)) =
                        (slots.get(dst).copied(), slots.get(value).copied())
                    else {
                        return Err(refusal(format!(
                            "`Some` in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str("    mov x9, #1\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(base)));
                    let size = crate::native::slots_of(module, &types[value.0 as usize]);
                    for step in 0..size {
                        text.push_str(&format!(
                            "    ldr x9, [sp, #{}]\n",
                            offset_of(source + step)
                        ));
                        text.push_str(&format!(
                            "    str x9, [sp, #{}]\n",
                            offset_of(base + 1 + step)
                        ));
                    }
                }
                Inst::None { dst, .. } => {
                    let Some(base) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "`None` in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    text.push_str("    mov x9, #0\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(base)));
                }
                Inst::IsSome { dst, value } => {
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "`is_some` in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    let done = format!("{}.some{}_done", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(base)));
                    text.push_str("    mov x11, #0\n");
                    text.push_str("    cbz x9, ");
                    text.push_str(&format!("{done}\n"));
                    text.push_str("    mov x11, #1\n");
                    text.push_str(&format!("{done}:\n"));
                    text.push_str(&format!("    str x11, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Bool);
                }
                Inst::Unwrap { dst, value } => {
                    // The value's slots, which start after the tag. The reference copies them
                    // without reading the tag, and the checker is what says the optional is `Some`.
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "`unwrap` in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    let size = crate::native::slots_of(module, &types[value.0 as usize]) - 1;
                    for step in 0..size {
                        text.push_str(&format!(
                            "    ldr x9, [sp, #{}]\n",
                            offset_of(base + 1 + step)
                        ));
                        text.push_str(&format!(
                            "    str x9, [sp, #{}]\n",
                            offset_of(target + step)
                        ));
                    }
                }
                Inst::Case {
                    dst,
                    enumeration,
                    case,
                    fields,
                } => {
                    // A case is the tag at the value's own slot and its fields from the next one,
                    // which is the layout `slots_of` gives an enum: one slot for the tag and the
                    // widest case's fields after it. A field that takes more than one slot is
                    // refused by name rather than written as its first slot.
                    let Some(definition) =
                        module.enums.iter().find(|other| &other.name == enumeration)
                    else {
                        return Err(refusal(format!(
                            "a case of an enum `{enumeration}` in `{}` that the module does not \
                             declare",
                            function.name
                        )));
                    };
                    let Some(index) = definition.cases.iter().position(|(name, _)| name == case)
                    else {
                        return Err(refusal(format!(
                            "a case `{case}` in `{}` that `{enumeration}` does not declare",
                            function.name
                        )));
                    };
                    let Some(base) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a case in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let declared = definition
                        .cases
                        .get(index)
                        .map(|(_, fields)| fields.len())
                        .unwrap_or(0);
                    if fields.len() != declared {
                        return Err(refusal(format!(
                            "a case `{case}` in `{}` built with {} values where its declaration \
                             names {declared}",
                            function.name,
                            fields.len()
                        )));
                    }
                    // A case's fields take the slots their types need, laid out from the tag in
                    // the order the declaration names them, which is the layout `slots_of` gives the
                    // enum: one slot for the tag and the widest case's fields after it.
                    let mut at = 1;
                    for field in fields.iter() {
                        let width = crate::native::slots_of(module, &types[field.0 as usize]);
                        let Some(source) = slots.get(field).copied() else {
                            return Err(refusal(format!(
                                "a case in `{}` built from a value `{}` never computed",
                                function.name, field.0
                            )));
                        };
                        for step in 0..width {
                            text.push_str(&format!(
                                "    ldr x9, [sp, #{}]\n",
                                offset_of(source + step)
                            ));
                            text.push_str(&format!(
                                "    str x9, [sp, #{}]\n",
                                offset_of(base + at + step)
                            ));
                        }
                        at += width;
                    }
                    text.push_str(&format!("    {}\n", mov_wide("x9", index)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(base)));
                }
                Inst::IsCase { dst, value, case } => {
                    // The tag is the value's own slot, and the case's index is the position of its
                    // name in the declaration. The answer is a `Bool` in a slot of its own, written
                    // as one or zero rather than with a conditional set, because this assembler has
                    // no `cset`.
                    // The declaration a case name belongs to is the value's type, and a value whose
                    // type is not an enum is a hole in the map rather than something to guess at.
                    let Type::Enum(name) = types[value.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a case test in `{}` of a value `{}` whose type is `{}`, which is not an \
                             enum",
                            function.name,
                            value.0,
                            types[value.0 as usize].written()
                        )));
                    };
                    let Some(definition) = module.enums.iter().find(|other| other.name == name)
                    else {
                        return Err(refusal(format!(
                            "a case test in `{}` of an enum `{name}` the module does not declare",
                            function.name
                        )));
                    };
                    let Some(index) = definition.cases.iter().position(|(other, _)| other == case)
                    else {
                        return Err(refusal(format!(
                            "a case `{case}` in `{}` that `{name}` does not declare",
                            function.name
                        )));
                    };
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a case test in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    let done = format!("{}.case{}_done", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(base)));
                    text.push_str(&format!("    {}\n", mov_wide("x10", index)));
                    text.push_str("    mov x11, #0\n");
                    text.push_str("    cmp x9, x10\n");
                    text.push_str(&format!("    b.ne {done}\n"));
                    text.push_str("    mov x11, #1\n");
                    text.push_str(&format!("{done}:\n"));
                    text.push_str(&format!("    str x11, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Bool);
                }
                Inst::CaseField {
                    dst,
                    value,
                    case,
                    index,
                } => {
                    // A field of a case is the slot after the tag, at the field's own position, and
                    // the declaration is what says whether the case has that many fields.
                    let Type::Enum(name) = types[value.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a field of a case in `{}` of a value `{}` whose type is `{}`, which is \
                             not an enum",
                            function.name,
                            value.0,
                            types[value.0 as usize].written()
                        )));
                    };
                    let declared = module
                        .enums
                        .iter()
                        .find(|other| other.name == name)
                        .and_then(|other| other.cases.iter().find(|(other, _)| other == case))
                        .map(|(_, fields)| fields.clone());
                    let Some(declared) = declared else {
                        return Err(refusal(format!(
                            "a case `{case}` in `{}` that `{name}` does not declare",
                            function.name
                        )));
                    };
                    let Some(field) = declared.get(*index) else {
                        return Err(refusal(format!(
                            "field {} of a case `{case}` in `{}`, which declares {}",
                            index,
                            function.name,
                            declared.len()
                        )));
                    };
                    let (Some(base), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a field of a case in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    // The field starts after the tag and after every field before it, and it is
                    // every one of its slots: a field of a struct inside a case is read whole.
                    let at = field_offset(module, &declared, *index);
                    let width = crate::native::slots_of(module, field);
                    for step in 0..width {
                        text.push_str(&format!(
                            "    ldr x9, [sp, #{}]\n",
                            offset_of(base + at + step)
                        ));
                        text.push_str(&format!(
                            "    str x9, [sp, #{}]\n",
                            offset_of(target + step)
                        ));
                    }
                    let kind = match field {
                        Type::I64 => Some(Representation::Int),
                        Type::Bool => Some(Representation::Bool),
                        Type::String => Some(Representation::Text),
                        Type::F64 => Some(Representation::Float),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        representations.insert(*dst, kind);
                    }
                }
                Inst::Field { dst, value, index } => {
                    // A field is the slot at the value's own slot plus the field's index, which is
                    // the layout `Build` wrote: no pointer is followed and nothing is allocated.
                    let Some(base) = slots.get(value).copied() else {
                        return Err(refusal(format!(
                            "a field of a value `{}` never computed",
                            value.0
                        )));
                    };
                    let Some(target) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a field in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let declared: Option<Vec<Type>> = match &types[value.0 as usize] {
                        Type::Struct(name) => module
                            .structs
                            .iter()
                            .find(|other| &other.name == name)
                            .map(|other| other.fields.iter().map(|(_, ty)| ty.clone()).collect()),
                        _ => None,
                    };
                    let at = match &declared {
                        Some(fields) => field_offset(module, fields, *index),
                        // A value whose type the map does not name a struct for has no declared
                        // layout: one slot per field is what this back end wrote before widths, and
                        // an unknown type reaching here is a hole in the map rather than a shape to
                        // guess at, so the read stays where the index says.
                        None => 1 + index,
                    };
                    let width = match &declared {
                        Some(fields) => fields
                            .get(*index)
                            .map(|ty| crate::native::slots_of(module, ty))
                            .unwrap_or(1),
                        None => 1,
                    };
                    for step in 0..width {
                        text.push_str(&format!(
                            "    ldr x2, [sp, #{}]\n",
                            offset_of(base + at + step)
                        ));
                        text.push_str(&format!(
                            "    str x2, [sp, #{}]\n",
                            offset_of(target + step)
                        ));
                    }
                    // The field's kind is the declaration's type for that index, so a field that is
                    // an `Int64` prints as a number and a field that is a text prints as one.
                    if let Type::Struct(name) = &types[value.0 as usize] {
                        let field = module
                            .structs
                            .iter()
                            .find(|other| &other.name == name)
                            .and_then(|other| other.fields.get(*index))
                            .map(|(_, ty)| ty.clone());
                        let kind = match field {
                            Some(Type::I64) => Some(Representation::Int),
                            Some(Type::Bool) => Some(Representation::Bool),
                            Some(Type::F64) => Some(Representation::Float),
                            Some(Type::String) => Some(Representation::Text),
                            // A field whose declared type is a tuple is a tuple, and the reader of
                            // this slot is told so rather than left with silence.
                            Some(Type::Tuple(_)) => Some(Representation::Tuple),
                            _ => None,
                        };
                        if let Some(kind) = kind {
                            representations.insert(*dst, kind);
                        }
                    }
                }
                Inst::List { dst, ty, values } => {
                    // A list is one handle to a run of slots this program owns: the length at the
                    // handle and the values after it, with two words in front reserved so the text
                    // length word at `-8` stays a text's alone (part 16 §16.5). Only single-slot
                    // elements are written here; a list of a wider element type is refused by name
                    // rather than laid out wrongly.
                    let Type::List(element) = ty else {
                        return Err(refusal(format!(
                            "a list in `{}` whose type is not a list",
                            function.name
                        )));
                    };
                    // A list's values take the slots their type needs (part 16 §16.5): the
                    // element's width is the map's answer, so a list of structs is laid out the way
                    // a list of integers is, one element's slots after another.
                    let width = crate::native::slots_of(module, element.as_ref());
                    // Two reserved words, the length word and one word per value: the handle is the
                    // length word, so the values start eight bytes after it and the last one ends
                    // at `16 + 8 + 8 * len`. Allocating `16 + 8 * len` wrote the last value eight
                    // bytes past the block, and the next allocation's own count word landed on it -
                    // a list printed correctly until a second list was built beside it.
                    let size = 24 + 8 * width * values.len();
                    text.push_str(&format!("    {}\n", mov_wide("x0", size)));
                    text.push_str("    bl yev_alloc\n");
                    text.push_str("    add x0, x0, #16\n");
                    text.push_str(&format!("    {}\n", mov_wide("x1", values.len())));
                    text.push_str("    str x1, [x0]\n");
                    for (index, value) in values.iter().enumerate() {
                        let Some(slot) = slots.get(value) else {
                            return Err(refusal(format!(
                                "a list in `{}` of a value `{}` never computed",
                                function.name, value.0
                            )));
                        };
                        for step in 0..width {
                            text.push_str(&format!(
                                "    ldr x2, [sp, #{}]\n",
                                offset_of(*slot + step)
                            ));
                            text.push_str(&format!(
                                "    str x2, [x0, #{}]\n",
                                8 * (1 + index * width + step)
                            ));
                        }
                    }
                    let Some(slot) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a list in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*slot)));
                    representations.insert(*dst, Representation::List);
                }
                Inst::TextLength { dst, value } => {
                    // A text is a handle to bytes with its length in the eight bytes in front of
                    // them, so its length is one load at a negative offset (part 16 §16.5).
                    let (Some(source), Some(target)) =
                        (slots.get(value).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "the length of a text `{}` never computed, in `{}`",
                            value.0, function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    sub x10, x9, #8\n");
                    text.push_str("    ldr x9, [x10]\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::TextByte {
                    dst,
                    text: source,
                    position,
                } => {
                    // A byte of a text is read after the position is checked against the length:
                    // a position the text does not have stops the run with the interpreter's
                    // sentence, so a stop reads the same on either path. The comparison is
                    // unsigned, so a negative position is outside the text too.
                    let (Some(from), Some(where_), Some(target)) = (
                        slots.get(source).copied(),
                        slots.get(position).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a byte of a text in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let fault = format!("{}.text_byte{}_fault", entry(&function.name), dst.0);
                    let done = format!("{}.text_byte{}_done", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(from)));
                    text.push_str("    sub x10, x9, #8\n");
                    text.push_str("    ldr x10, [x10]\n");
                    text.push_str(&format!("    ldr x11, [sp, #{}]\n", offset_of(where_)));
                    text.push_str("    cmp x11, x10\n");
                    text.push_str(&format!("    b.hs {fault}\n"));
                    text.push_str("    add x12, x9, x11\n");
                    text.push_str("    ldrb w13, [x12]\n");
                    text.push_str(&format!("    str x13, [sp, #{}]\n", offset_of(target)));
                    text.push_str(&format!("    b {done}\n"));
                    text.push_str(&format!("{fault}:\n"));
                    text.push_str("    mov x0, x10\n");
                    text.push_str("    mov x1, x11\n");
                    text.push_str("    bl yev_text_byte_fault\n");
                    text.push_str(&format!("{done}:\n"));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::Append {
                    dst,
                    value,
                    element,
                    in_place,
                } => {
                    // `push` answers a new list rather than writing into the one it was given,
                    // because a list is a value: the values are copied into a run one element
                    // longer and the operand is untouched (part 16 §16.5). The copy is what the
                    // reference does when the list cannot be grown where it is, and it is always
                    // correct, so `in_place` is answered by copying too - slower and never wrong.
                    let Type::List(item) = types[value.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a push in `{}` of a value whose type is not a list",
                            function.name
                        )));
                    };
                    // A push copies every slot of every element it carries, so the element's width
                    // is the stride: a list of structs grows the way a list of integers does
                    // (part 16 §16.5).
                    let size = crate::native::slots_of(module, &item);
                    let (Some(source), Some(added), Some(target)) = (
                        slots.get(value).copied(),
                        slots.get(element).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a push in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let copy = format!("{}.append{}_copy", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    if *in_place {
                        // The operand is this push's alone, so the block it sits in may grow where
                        // it is: `yev_list_grow` advances the bump pointer and rewrites the size
                        // word when the block is the last one, and answers a moved handle otherwise,
                        // so this arm does not know which happened. The slots wanted are the slots
                        // the list holds once the element is on it, which is the width times the
                        // length plus one.
                        text.push_str("    ldr x1, [x9]\n");
                        text.push_str("    add x1, x1, #1\n");
                        text.push_str(&format!("    mov x15, #{}\n", size));
                        text.push_str("    mul x1, x1, x15\n");
                        text.push_str("    mov x0, x9\n");
                        text.push_str("    bl yev_list_grow\n");
                        text.push_str("    ldr x1, [x0]\n");
                        text.push_str("    add x2, x1, #1\n");
                        text.push_str("    str x2, [x0]\n");
                        text.push_str(&format!("    mov x15, #{}\n", 8 * size));
                        text.push_str("    mul x3, x1, x15\n");
                        text.push_str("    add x3, x3, #8\n");
                        text.push_str("    add x3, x3, x0\n");
                        for step in 0..size {
                            text.push_str(&format!(
                                "    ldr x16, [sp, #{}]\n",
                                offset_of(added + step)
                            ));
                            text.push_str(&format!("    str x16, [x3, #{}]\n", 8 * step));
                        }
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target)));
                    } else {
                        // The operand is still a list something may read, so the block it sits in is
                        // not touched: a block one element wider is allocated, the values are
                        // copied, and the new element goes after them. The fresh block is the last
                        // one, so a later push on this list can grow it where it is.
                        text.push_str("    ldr x13, [x9]\n");
                        text.push_str(&format!("    mov x14, #{}\n", 8 * size));
                        text.push_str("    mul x15, x13, x14\n");
                        text.push_str(&format!("    add x0, x15, #{}\n", 8 * size + 32));
                        text.push_str("    bl yev_alloc\n");
                        text.push_str("    add x0, x0, #16\n");
                        text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                        text.push_str("    ldr x13, [x9]\n");
                        text.push_str("    add x14, x13, #1\n");
                        text.push_str("    str x14, [x0]\n");
                        text.push_str(&format!("    mov x15, #{}\n", 8 * size));
                        text.push_str("    mul x15, x13, x15\n");
                        text.push_str("    add x9, x9, #8\n");
                        text.push_str("    add x11, x0, #8\n");
                        text.push_str("    mov x14, #0\n");
                        text.push_str(&format!("{copy}:\n"));
                        text.push_str("    cmp x14, x15\n");
                        text.push_str(&format!("    b.hs {copy}_done\n"));
                        text.push_str("    ldr x16, [x9]\n");
                        text.push_str("    str x16, [x11]\n");
                        text.push_str("    add x9, x9, #8\n");
                        text.push_str("    add x11, x11, #8\n");
                        text.push_str("    add x14, x14, #8\n");
                        text.push_str(&format!("    b {copy}\n"));
                        text.push_str(&format!("{copy}_done:\n"));
                        for step in 0..size {
                            text.push_str(&format!(
                                "    ldr x16, [sp, #{}]\n",
                                offset_of(added + step)
                            ));
                            text.push_str(&format!("    str x16, [x11, #{}]\n", 8 * step));
                        }
                        text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target)));
                    }
                    representations.insert(*dst, Representation::List);
                }
                Inst::Subsequence {
                    dst,
                    ty,
                    list,
                    from,
                    to,
                } => {
                    // The range has to be inside the list: `from` cannot come after `to`, and `to`
                    // cannot come after the length. Both are read unsigned, so a negative bound is
                    // not inside anything, and a run that asks for a range the list does not have
                    // stops in the interpreter's words rather than copying something else
                    // (part 16 §16.5).
                    let Type::List(element) = ty else {
                        return Err(refusal(format!(
                            "a subsequence in `{}` whose type is not a list",
                            function.name
                        )));
                    };
                    // A copy of a range moves every slot of each value it copies, not one: the
                    // element's width is the map's answer, and the copy below walks the bytes the
                    // range holds rather than the values, so the width is the stride (part 16
                    // §16.5).
                    let size = crate::native::slots_of(module, element);
                    let (Some(source), Some(start), Some(end), Some(target)) = (
                        slots.get(list).copied(),
                        slots.get(from).copied(),
                        slots.get(to).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a subsequence in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let fault = format!("{}.subseq{}_fault", entry(&function.name), dst.0);
                    let done = format!("{}.subseq{}_done", entry(&function.name), dst.0);
                    let copy = format!("{}.subseq{}_copy", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x10, [x9]\n");
                    text.push_str(&format!("    ldr x11, [sp, #{}]\n", offset_of(start)));
                    text.push_str(&format!("    ldr x12, [sp, #{}]\n", offset_of(end)));
                    text.push_str("    cmp x11, x12\n");
                    text.push_str(&format!("    b.hi {fault}\n"));
                    text.push_str("    cmp x12, x10\n");
                    text.push_str(&format!("    b.hi {fault}\n"));
                    text.push_str("    sub x13, x12, x11\n");
                    text.push_str(&format!("    mov x14, #{}\n", 8 * size));
                    text.push_str("    mul x0, x13, x14\n");
                    text.push_str("    add x0, x0, #24\n");
                    text.push_str("    bl yev_alloc\n");
                    // The bounds are read again rather than carried: the allocation is a call, and
                    // the registers below it are the callee's to lose.
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str(&format!("    ldr x11, [sp, #{}]\n", offset_of(start)));
                    text.push_str(&format!("    ldr x12, [sp, #{}]\n", offset_of(end)));
                    text.push_str("    sub x13, x12, x11\n");
                    text.push_str(&format!("    mov x14, #{}\n", 8 * size));
                    text.push_str("    mul x15, x13, x14\n");
                    text.push_str("    add x16, x0, #24\n");
                    text.push_str("    add x16, x16, x15\n");
                    text.push_str("    add x0, x0, #16\n");
                    text.push_str("    sub x17, x0, #16\n");
                    text.push_str("    str x16, [x17]\n");
                    text.push_str("    str x13, [x0]\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target)));
                    // The source starts at the list's first value plus the first bound, and the
                    // copy runs over the slots the range holds.
                    text.push_str(&format!("    mov x14, #{}\n", 8 * size));
                    text.push_str("    mul x11, x11, x14\n");
                    text.push_str("    add x9, x9, #8\n");
                    text.push_str("    add x9, x9, x11\n");
                    text.push_str("    add x10, x0, #8\n");
                    text.push_str("    mov x11, #0\n");
                    text.push_str(&format!("{copy}:\n"));
                    text.push_str("    cmp x11, x15\n");
                    text.push_str(&format!("    b.hs {done}\n"));
                    text.push_str("    ldr x12, [x9]\n");
                    text.push_str("    str x12, [x10]\n");
                    text.push_str("    add x9, x9, #8\n");
                    text.push_str("    add x10, x10, #8\n");
                    text.push_str("    add x11, x11, #8\n");
                    text.push_str(&format!("    b {copy}\n"));
                    text.push_str(&format!("{fault}:\n"));
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x0, [x9]\n");
                    text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(start)));
                    text.push_str(&format!("    ldr x2, [sp, #{}]\n", offset_of(end)));
                    text.push_str("    bl yev_subsequence_fault\n");
                    text.push_str(&format!("{done}:\n"));
                    representations.insert(*dst, Representation::List);
                }
                Inst::ReadBytes { dst, path } => {
                    // The file's bytes as a list, or `none` when it cannot be opened: the answer is
                    // a tag and a handle, and the tag says which (part 20 §20.5).
                    let (Some(from), Some(target)) =
                        (slots.get(path).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a read of a file in `{}` of a path never computed",
                            function.name
                        )));
                    };
                    let none = format!("{}.read{}_none", entry(&function.name), dst.0);
                    let done = format!("{}.read{}_done", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(from)));
                    text.push_str("    sub x9, x0, #8\n");
                    text.push_str("    ldr x1, [x9]\n");
                    text.push_str("    bl yev_read_file\n");
                    text.push_str(&format!("    cbz x0, {none}\n"));
                    text.push_str("    bl yev_bytes_to_list\n");
                    text.push_str("    mov x9, #1\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target)));
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target + 1)));
                    text.push_str(&format!("    b {done}\n"));
                    text.push_str(&format!("{none}:\n"));
                    text.push_str("    mov x9, #0\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target)));
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(target + 1)));
                    text.push_str(&format!("{done}:\n"));
                }
                Inst::Length { dst, value } => {
                    let Some(slot) = slots.get(value) else {
                        return Err(refusal(format!(
                            "the length of a value `{}` never computed",
                            value.0
                        )));
                    };
                    let Some(target) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a length in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*slot)));
                    text.push_str("    ldr x9, [x9]\n");
                    text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*target)));
                    representations.insert(*dst, Representation::Int);
                }
                Inst::Convert { dst, value, to } => {
                    let (Some(source), Some(target)) = (slots.get(value), slots.get(dst)) else {
                        return Err(refusal(format!(
                            "a conversion in `{}` of a value or into a place never computed",
                            function.name
                        )));
                    };
                    // What the conversion starts from is the value's representation, and a value
                    // with none is refused by name rather than converted as an integer.
                    let from = match representations.get(value) {
                        Some(Representation::Float) => Representation::Float,
                        Some(Representation::Bool) => Representation::Bool,
                        Some(Representation::Int) => Representation::Int,
                        _ => {
                            return Err(refusal(format!(
                                "a conversion in `{}` of a value whose representation this back end \
                                 does not know: it would be converted as a whole number",
                                function.name
                            )));
                        }
                    };
                    match (from, to) {
                        // A whole number widened: `scvtf` rounds to nearest, which is what the
                        // interpreter answers for the one value that cannot be written exactly.
                        (Representation::Int, crate::yir::Type::F64) => {
                            text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*source)));
                            text.push_str("    scvtf d0, x0\n");
                            text.push_str("    fmov x9, d0\n");
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*target)));
                            representations.insert(*dst, Representation::Float);
                        }
                        // A fraction truncated towards zero, range-checked first: the machine's own
                        // conversion answers a value nobody asked for outside the range, so the
                        // comparison with both ends happens before it (part 07 §7.1).
                        (Representation::Float, crate::yir::Type::I64) => {
                            let outside =
                                format!("{}.convert{}", entry(&function.name), slots[dst]);
                            let inside =
                                format!("{}.convert_ok{}", entry(&function.name), slots[dst]);
                            text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*source)));
                            text.push_str("    fmov d0, x9\n");
                            text.push_str(&format!(
                                "    {}\n",
                                mov_wide("x12", (2f64.powi(63)).to_bits() as usize)
                            ));
                            text.push_str("    fmov d1, x12\n");
                            text.push_str("    fcmp d0, d1\n");
                            text.push_str(&format!("    b.ge {outside}\n"));
                            text.push_str(&format!(
                                "    {}\n",
                                mov_wide("x12", (-(2f64.powi(63))).to_bits() as usize)
                            ));
                            text.push_str("    fmov d1, x12\n");
                            text.push_str("    fcmp d0, d1\n");
                            text.push_str(&format!("    b.lt {outside}\n"));
                            text.push_str("    fcvtzs x9, d0\n");
                            text.push_str(&format!("    str x9, [sp, #{}]\n", offset_of(*target)));
                            text.push_str(&format!("    b {inside}\n"));
                            text.push_str(&format!("{outside}:\n"));
                            text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*source)));
                            text.push_str("    bl yev_convert_stop\n");
                            text.push_str(&format!("{inside}:\n"));
                            representations.insert(*dst, Representation::Int);
                        }
                        _ => {
                            return Err(refusal(format!(
                                "a conversion from a value of one kind to `{to:?}` in `{}`: this \
                                 back end converts a whole number to a fraction and a fraction to a \
                                 whole number, and nothing else",
                                function.name
                            )));
                        }
                    }
                }
                Inst::At { dst, value, index } => {
                    // The length is the first slot, so a position is inside the list when it is
                    // below it read unsigned: a negative position is below nothing. A position
                    // outside stops the run with the interpreter's sentence and its two numbers.
                    let (Some(list), Some(position)) = (slots.get(value), slots.get(index)) else {
                        return Err(refusal(format!(
                            "a position in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let Some(target) = slots.get(dst) else {
                        return Err(refusal(format!(
                            "a position in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    let outside = format!("{}.at{}", entry(&function.name), slots[dst]);
                    let inside = format!("{}.at_ok{}", entry(&function.name), slots[dst]);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(*list)));
                    text.push_str("    ldr x11, [x9]\n");
                    text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(*position)));
                    text.push_str("    cmp x10, x11\n");
                    text.push_str(&format!("    b.lo {inside}\n"));
                    text.push_str(&format!("{outside}:\n"));
                    for (label, length) in [
                        ("yev_at_head", crate::native::AT_HEAD.len()),
                        ("yev_at_middle", crate::native::AT_MIDDLE.len()),
                        ("yev_at_tail", crate::native::AT_TAIL.len()),
                    ] {
                        text.push_str("    mov x0, #2\n");
                        text.push_str(&format!("    adr x1, {label}\n"));
                        text.push_str("    add x1, x1, #8\n");
                        text.push_str(&format!("    mov x2, #{length}\n"));
                        text.push_str("    bl yev_write\n");
                        if label == "yev_at_head" {
                            text.push_str("    mov x0, x11\n");
                            text.push_str("    bl yev_print_i64_err\n");
                        } else if label == "yev_at_middle" {
                            text.push_str(&format!(
                                "    ldr x0, [sp, #{}]\n",
                                offset_of(*position)
                            ));
                            text.push_str("    bl yev_print_i64_err\n");
                        }
                    }
                    text.push_str("    mov x0, #1\n");
                    text.push_str(&format!("    mov x8, #{}\n", crate::aarch64::EXIT));
                    text.push_str("    svc #0\n");
                    // The element's kind comes from the list it was read out of: a float in a list of
                    // floats is a float here, and a conversion of it is a conversion of a float. Without
                    // this the element is an integer as far as the emitter knows, and a case that reads
                    // a fraction out of a list and truncates it is refused as a conversion of a whole
                    // number - which is what `convert_a_value_at_run_time_truncates` was doing.
                    let element = match &types[value.0 as usize] {
                        Type::List(element) => (**element).clone(),
                        other => {
                            return Err(refusal(format!(
                                "a position in `{}` of a value whose type is `{}`, which is not a \
                                 list",
                                function.name,
                                other.written()
                            )));
                        }
                    };
                    // Every element type gets its own representation and there is no default: a
                    // `_ => Int` here recorded an element of a list of text as an integer, and
                    // `print(texts[0])` then printed the pointer as a number - a program answering
                    // something false rather than refusing.
                    let representation = match &element {
                        Type::I64 => Representation::Int,
                        Type::F64 => Representation::Float,
                        Type::Bool => Representation::Bool,
                        Type::String => Representation::Text,
                        Type::List(_) => Representation::List,
                        Type::Struct(_) => Representation::Struct,
                        Type::Function(_, _) => Representation::Function,
                        other => {
                            return Err(refusal(format!(
                                "an element of a list of `{}` in `{}`: this back end has no \
                                 representation for that element yet",
                                other.written(),
                                function.name
                            )));
                        }
                    };
                    // A position is the element's own slots, so the stride is the element's width
                    // and the read is every one of them: one slot here answered a struct's first
                    // field and left the rest at whatever the next value wrote (part 16 §16.5).
                    let size = crate::native::slots_of(module, &element);
                    text.push_str(&format!("{inside}:\n"));
                    text.push_str(&format!("    mov x12, #{}\n", 8 * size));
                    text.push_str("    mul x13, x10, x12\n");
                    text.push_str("    add x13, x13, #8\n");
                    text.push_str("    add x13, x13, x9\n");
                    for step in 0..size {
                        text.push_str(&format!("    ldr x14, [x13, #{}]\n", 8 * step));
                        text.push_str(&format!(
                            "    str x14, [sp, #{}]\n",
                            offset_of(*target + step)
                        ));
                    }
                    representations.insert(*dst, representation);
                }
                Inst::IntText { dst, value } => {
                    // The digits are the runtime's: it writes them into a block in the arena and
                    // answers the text, whose length sits in the eight bytes in front of its bytes
                    // (part 16 §16.5). The block is the allocator's, so the text outlives this frame
                    // and can be stored, joined or printed like any other.
                    let (Some(slot), Some(source)) = (slots.get(dst), slots.get(value)) else {
                        return Err(refusal(format!(
                            "`int_text` in `{}` whose value or answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*source)));
                    text.push_str("    bl yev_int_text\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*slot)));
                    representations.insert(*dst, Representation::Text);
                }
                Inst::TextSlice {
                    dst,
                    text: source,
                    from,
                    to,
                } => {
                    // The bounds are checked against the length word first, then each cut against
                    // the shape of the bytes, and only then is the answer built: a text's bytes are
                    // its own, so a slice is a new run in the arena with the count in front of it,
                    // which is what `yev_text_concat` writes and what every text this back end
                    // produces looks like (part 16 §16.5). The two stops carry the interpreter's
                    // sentences, so a stop reads the same on either path.
                    //
                    // The registers are `yev_text_concat`'s: the allocator writes `x0` and `x9` to
                    // `x13`, so the source pointer, the two bounds and the count live in `x14` to
                    // `x17` across the call.
                    let (Some(text_slot), Some(from_slot), Some(to_slot), Some(dst_slot)) = (
                        slots.get(source),
                        slots.get(from),
                        slots.get(to),
                        slots.get(dst),
                    ) else {
                        return Err(refusal(format!(
                            "a `text_slice` in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let at = format!("{}.slice{}", entry(&function.name), dst.0);
                    let fault = format!("{at}_fault");
                    let cut = format!("{at}_cut");
                    let from_ok = format!("{at}_from");
                    let to_ok = format!("{at}_to");
                    let copy = format!("{at}_copy");
                    let copied = format!("{at}_copied");
                    let done = format!("{at}_done");
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(*text_slot)));
                    text.push_str("    sub x9, x0, #8\n");
                    text.push_str("    ldr x14, [x9]\n");
                    text.push_str(&format!("    ldr x1, [sp, #{}]\n", offset_of(*from_slot)));
                    text.push_str(&format!("    ldr x2, [sp, #{}]\n", offset_of(*to_slot)));
                    text.push_str("    cmp x1, #0\n");
                    text.push_str(&format!("    b.lt {fault}\n"));
                    text.push_str("    cmp x2, x1\n");
                    text.push_str(&format!("    b.lt {fault}\n"));
                    text.push_str("    cmp x2, x14\n");
                    text.push_str(&format!("    b.gt {fault}\n"));
                    text.push_str(&format!("    cbz x1, {from_ok}\n"));
                    text.push_str("    cmp x1, x14\n");
                    text.push_str(&format!("    b.eq {from_ok}\n"));
                    text.push_str("    add x12, x0, x1\n");
                    text.push_str("    ldrb w15, [x12]\n");
                    // A continuation byte is one whose top two bits are `10`, which is
                    // a value from 128 to 191: two compares rather than a mask, because
                    // this assembler has no `and`.
                    text.push_str("    cmp x15, #128\n");
                    text.push_str(&format!("    b.lo {from_ok}\n"));
                    text.push_str("    cmp x15, #192\n");
                    text.push_str(&format!("    b.lo {cut}\n"));
                    text.push_str(&format!("{from_ok}:\n"));
                    text.push_str("    cmp x2, x14\n");
                    text.push_str(&format!("    b.eq {to_ok}\n"));
                    text.push_str("    add x12, x0, x2\n");
                    text.push_str("    ldrb w15, [x12]\n");
                    // A continuation byte is one whose top two bits are `10`, which is
                    // a value from 128 to 191: two compares rather than a mask, because
                    // this assembler has no `and`.
                    text.push_str("    cmp x15, #128\n");
                    text.push_str(&format!("    b.lo {to_ok}\n"));
                    text.push_str("    cmp x15, #192\n");
                    text.push_str(&format!("    b.lo {cut}\n"));
                    text.push_str(&format!("{to_ok}:\n"));
                    text.push_str("    add x15, x0, x1\n");
                    text.push_str("    sub x16, x2, x1\n");
                    // The request is the length alone, for the reason `yev_text_concat`'s copying
                    // path gives: the allocator writes the count word, and a block that carries
                    // eight bytes no text can use is a block whose end the length does not name.
                    text.push_str("    mov x0, x16\n");
                    text.push_str("    bl yev_alloc\n");
                    text.push_str("    sub x9, x0, #8\n");
                    text.push_str("    str x16, [x9]\n");
                    text.push_str("    mov x17, #0\n");
                    text.push_str(&format!("{copy}:\n"));
                    text.push_str("    cmp x17, x16\n");
                    text.push_str(&format!("    b.hs {copied}\n"));
                    text.push_str("    add x12, x15, x17\n");
                    text.push_str("    ldrb w13, [x12]\n");
                    text.push_str("    add x12, x0, x17\n");
                    text.push_str("    strb w13, [x12]\n");
                    text.push_str("    add x17, x17, #1\n");
                    text.push_str(&format!("    b {copy}\n"));
                    text.push_str(&format!("{copied}:\n"));
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(*dst_slot)));
                    text.push_str(&format!("    b {done}\n"));
                    text.push_str(&format!("{fault}:\n"));
                    text.push_str("    mov x0, x14\n");
                    text.push_str("    bl yev_text_slice_range\n");
                    text.push_str(&format!("{cut}:\n"));
                    text.push_str("    mov x0, x1\n");
                    text.push_str("    mov x1, x2\n");
                    text.push_str("    bl yev_text_slice_cut\n");
                    text.push_str(&format!("{done}:\n"));
                    representations.insert(*dst, Representation::Text);
                }
                Inst::Return { value } => {
                    if let Some(value) = value {
                        let Some(slot) = slots.get(value) else {
                            return Err(refusal(format!(
                                "a return of a value `{}` never computed",
                                function.name
                            )));
                        };
                        match sret {
                            Some(destination) => {
                                // A wide result is copied into the slots the caller named, one slot
                                // at a time, unrolled because the width is known here. Nothing is
                                // returned in a register: the caller's slots are the value.
                                text.push_str(&format!(
                                    "    ldr x9, [sp, #{}]\n",
                                    offset_of(destination)
                                ));
                                let width = crate::native::slots_of(module, &function.result);
                                for step in 0..width {
                                    text.push_str(&format!(
                                        "    ldr x2, [sp, #{}]\n",
                                        offset_of(slot + step)
                                    ));
                                    text.push_str(&format!("    str x2, [x9, #{}]\n", 8 * step));
                                }
                            }
                            None => {
                                text.push_str(&format!(
                                    "    ldr x0, [sp, #{}]\n",
                                    offset_of(*slot)
                                ));
                            }
                        }
                    }
                    text.push_str("    ldr x30, [sp]\n");
                    text.push_str(&frame_adjust("add", frame));
                    // The frame is given back and so is the depth: a call that returns leaves the
                    // count where it found it, which is what makes the limit a depth rather than a
                    // total.
                    text.push_str("    adr x9, yev_depth\n");
                    text.push_str("    ldr x10, [x9]\n");
                    text.push_str("    sub x10, x10, #1\n");
                    text.push_str("    str x10, [x9]\n");
                    text.push_str("    ret\n");
                }
                // The map and set instructions, each refused in words that name it and say
                // what is missing. They are here rather than in the catch-all below because a
                // debug form of an instruction is not a sentence a reader can act on, and
                // because each of these is a piece of work with a shape, not an unknown.
                Inst::Set { dst, ty, values } => {
                    // A set is the reference's layout slot for slot: a handle to a block with the
                    // count at the handle, the end of the block at `handle - 16`, a word beside it
                    // nothing reads yet, and one entry per element after the handle, in the order
                    // first written. A value
                    // written twice keeps the place it was first written in (part 10 §10.3).
                    let Type::Set(element) = ty else {
                        return Err(refusal(format!(
                            "a set in `{}` whose type is not a set",
                            function.name
                        )));
                    };
                    let Some(kind) = crate::native::key_kind(element) else {
                        return Err(refusal(format!(
                            "a set of `{}` in `{}`: this back end compares keys of `Int64`, \
                             `Bool` and `String`, and this element type has no comparison here",
                            element.written(),
                            function.name
                        )));
                    };
                    let size = crate::native::slots_of(module, element);
                    if size != 1 {
                        return Err(refusal(format!(
                            "a set of `{}` in `{}`: this back end lays out one slot per element \
                             and this element takes {}",
                            element.written(),
                            function.name,
                            size
                        )));
                    }
                    let Some(slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a set in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    // Four words of header and one entry per element: the allocator writes its own
                    // count word in the eight bytes before the block it answers, and the x86-64
                    // allocator does not, so a set here takes one word more than the reference's
                    // `3 + n` and the two layouts agree from the handle onward.
                    let bytes = 8 * (4 + values.len() * size);
                    text.push_str(&format!("    {}\n", mov_wide("x0", bytes)));
                    text.push_str("    bl yev_alloc\n");
                    text.push_str(&format!("    {}\n", mov_wide("x9", bytes)));
                    text.push_str("    add x9, x0, x9\n");
                    text.push_str("    add x0, x0, #16\n");
                    text.push_str("    sub x10, x0, #16\n");
                    text.push_str("    str x9, [x10]\n");
                    text.push_str("    mov x9, #0\n");
                    text.push_str("    str x9, [x0]\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(slot)));
                    for value in values.iter() {
                        let Some(source) = slots.get(value).copied() else {
                            return Err(refusal(format!(
                                "a set in `{}` of a value `{}` never computed",
                                function.name, value.0
                            )));
                        };
                        // A pointer to the slot, not the word in it: the runtime copies slots and
                        // compares slots, and a value handed over as a number is an address it
                        // would read through.
                        text.push_str(&format!("    add x1, sp, #{}\n", offset_of(source)));
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(slot)));
                        text.push_str(&format!("    mov x2, #{size}\n"));
                        text.push_str("    mov x3, #0\n");
                        text.push_str(&format!("    mov x4, #{kind}\n"));
                        text.push_str("    mov x5, x1\n");
                        text.push_str("    bl yev_map_insert\n");
                    }
                    representations.insert(*dst, Representation::Set);
                }
                Inst::SetHas { dst, set, value } => {
                    let Type::Set(element) = types[set.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a set lookup in `{}` of a value whose type is not a set",
                            function.name
                        )));
                    };
                    let Some(kind) = crate::native::key_kind(&element) else {
                        return Err(refusal(format!(
                            "a set lookup in `{}` of a `{}`, which this back end has no \
                             comparison for",
                            function.name,
                            element.written()
                        )));
                    };
                    let size = crate::native::slots_of(module, &element);
                    let (Some(from), Some(source), Some(target)) = (
                        slots.get(set).copied(),
                        slots.get(value).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a set lookup in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(from)));
                    text.push_str(&format!("    add x1, sp, #{}\n", offset_of(source)));
                    text.push_str(&format!("    mov x2, #{size}\n"));
                    text.push_str("    mov x3, #0\n");
                    text.push_str(&format!("    mov x4, #{kind}\n"));
                    text.push_str("    bl yev_map_find\n");
                    text.push_str("    add x9, x0, #1\n");
                    text.push_str("    mov x10, #0\n");
                    text.push_str("    cbz x9, 1f\n");
                    text.push_str("    mov x10, #1\n");
                    text.push_str("1:\n");
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Bool);
                }
                Inst::SetValues { dst, set } => {
                    // A set's values are the entries themselves, so the list is a copy of them in
                    // the order they were first written (part 10 §10.3), laid out the way a list
                    // is: the length at the handle and the values after it.
                    let Type::Set(element) = types[set.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a set's values in `{}` of a value whose type is not a set",
                            function.name
                        )));
                    };
                    let size = crate::native::slots_of(module, &element);
                    if size != 1 {
                        return Err(refusal(format!(
                            "a set's values in `{}` of a `{}`: this back end copies one slot per \
                             element and this one takes {}",
                            function.name,
                            element.written(),
                            size
                        )));
                    }
                    let (Some(from), Some(target)) =
                        (slots.get(set).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a set's values in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(from)));
                    text.push_str("    ldr x9, [x9]\n");
                    text.push_str("    mov x11, #8\n");
                    text.push_str("    mul x0, x9, x11\n");
                    text.push_str("    add x0, x0, #24\n");
                    text.push_str("    bl yev_alloc\n");
                    text.push_str("    add x9, x0, #24\n");
                    text.push_str(&format!("    ldr x10, [sp, #{}]\n", offset_of(from)));
                    text.push_str("    ldr x10, [x10]\n");
                    text.push_str("    mov x11, #8\n");
                    text.push_str("    mul x11, x10, x11\n");
                    text.push_str("    add x9, x9, x11\n");
                    text.push_str("    add x0, x0, #16\n");
                    text.push_str("    sub x12, x0, #16\n");
                    text.push_str("    str x9, [x12]\n");
                    text.push_str("    str x10, [x0]\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(target)));
                    text.push_str("    mov x12, #0\n");
                    text.push_str(&format!("    ldr x13, [sp, #{}]\n", offset_of(from)));
                    text.push_str("    add x13, x13, #8\n");
                    text.push_str("    add x14, x0, #8\n");
                    text.push_str("2:\n");
                    text.push_str("    cmp x12, x10\n");
                    text.push_str("    b.hs 3f\n");
                    text.push_str("    ldr x15, [x13]\n");
                    text.push_str("    str x15, [x14]\n");
                    text.push_str("    add x13, x13, #8\n");
                    text.push_str("    add x14, x14, #8\n");
                    text.push_str("    add x12, x12, #1\n");
                    text.push_str("    b 2b\n");
                    text.push_str("3:\n");
                    representations.insert(*dst, Representation::List);
                }
                Inst::Map {
                    dst,
                    ty,
                    keys,
                    values,
                } => {
                    // The reference's layout, the one a set already uses with no value slots: a
                    // handle to a block with the count at the handle, the end of the block at
                    // `handle - 16`, a word beside it nothing reads yet, and one entry per pair
                    // after the handle, the key
                    // first and the value after it, in the order the keys were first written. A key
                    // written twice keeps its place and takes the last value (part 10 §10.3).
                    let Type::Map(key, value) = ty else {
                        return Err(refusal(format!(
                            "a map in `{}` whose type is not a map",
                            function.name
                        )));
                    };
                    let Some(kind) = crate::native::key_kind(key) else {
                        return Err(refusal(format!(
                            "a map keyed by `{}` in `{}`: this back end compares keys of `Int64`, \
                             `Bool` and `String`, and this key type has no comparison here",
                            key.written(),
                            function.name
                        )));
                    };
                    let key_slots = crate::native::slots_of(module, key);
                    let value_slots = crate::native::slots_of(module, value);
                    if key_slots != 1 || value_slots != 1 {
                        return Err(refusal(format!(
                            "a map of `{}` to `{}` in `{}`: this back end lays out one slot for a \
                             key and one for a value, and this map takes {} and {}",
                            key.written(),
                            value.written(),
                            function.name,
                            key_slots,
                            value_slots
                        )));
                    }
                    let Some(slot) = slots.get(dst).copied() else {
                        return Err(refusal(format!(
                            "a map in `{}` with nowhere to live",
                            function.name
                        )));
                    };
                    if keys.len() != values.len() {
                        return Err(refusal(format!(
                            "a map in `{}` written with {} keys and {} values",
                            function.name,
                            keys.len(),
                            values.len()
                        )));
                    }
                    let bytes = 8 * (4 + keys.len() * (key_slots + value_slots));
                    text.push_str(&format!("    {}\n", mov_wide("x0", bytes)));
                    text.push_str("    bl yev_alloc\n");
                    text.push_str(&format!("    {}\n", mov_wide("x9", bytes)));
                    text.push_str("    add x9, x0, x9\n");
                    text.push_str("    add x0, x0, #16\n");
                    text.push_str("    sub x10, x0, #16\n");
                    text.push_str("    str x9, [x10]\n");
                    text.push_str("    mov x9, #0\n");
                    text.push_str("    str x9, [x0]\n");
                    text.push_str(&format!("    str x0, [sp, #{}]\n", offset_of(slot)));
                    for (key_value, value_value) in keys.iter().zip(values.iter()) {
                        let (Some(key_slot), Some(value_slot)) = (
                            slots.get(key_value).copied(),
                            slots.get(value_value).copied(),
                        ) else {
                            return Err(refusal(format!(
                                "a map in `{}` of a key or a value never computed",
                                function.name
                            )));
                        };
                        text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(slot)));
                        text.push_str(&format!("    add x1, sp, #{}\n", offset_of(key_slot)));
                        text.push_str(&format!("    mov x2, #{key_slots}\n"));
                        text.push_str(&format!("    mov x3, #{value_slots}\n"));
                        text.push_str(&format!("    mov x4, #{kind}\n"));
                        text.push_str(&format!("    add x5, sp, #{}\n", offset_of(value_slot)));
                        text.push_str("    bl yev_map_insert\n");
                    }
                    representations.insert(*dst, Representation::Map);
                }
                Inst::MapHas { dst, map, key } => {
                    let Type::Map(key_type, value_type) = types[map.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a key test in `{}` of a value whose type is not a map",
                            function.name
                        )));
                    };
                    let Some(kind) = crate::native::key_kind(&key_type) else {
                        return Err(refusal(format!(
                            "a key test in `{}` of a map keyed by `{}`, which this back end has \
                             no comparison for",
                            function.name,
                            key_type.written()
                        )));
                    };
                    let key_slots = crate::native::slots_of(module, &key_type);
                    let value_slots = crate::native::slots_of(module, &value_type);
                    let (Some(from), Some(source), Some(target)) = (
                        slots.get(map).copied(),
                        slots.get(key).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a key test in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(from)));
                    text.push_str(&format!("    add x1, sp, #{}\n", offset_of(source)));
                    text.push_str(&format!("    mov x2, #{key_slots}\n"));
                    text.push_str(&format!("    mov x3, #{value_slots}\n"));
                    text.push_str(&format!("    mov x4, #{kind}\n"));
                    text.push_str("    bl yev_map_find\n");
                    text.push_str("    add x9, x0, #1\n");
                    text.push_str("    mov x10, #0\n");
                    text.push_str("    cbz x9, 1f\n");
                    text.push_str("    mov x10, #1\n");
                    text.push_str("1:\n");
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::Bool);
                }
                Inst::MapGet { dst, ty, map, key } => {
                    // The answer is an optional: the tag says whether the map holds the key, and
                    // the value's slots follow the tag. Nothing is copied from a map that does not
                    // hold the key (part 10 §10.3).
                    if !matches!(ty, Type::Optional(_)) {
                        return Err(refusal(format!(
                            "a map lookup in `{}` whose answer is not an optional",
                            function.name
                        )));
                    }
                    let Type::Map(key_type, value_type) = types[map.0 as usize].clone() else {
                        return Err(refusal(format!(
                            "a map lookup in `{}` of a value whose type is not a map",
                            function.name
                        )));
                    };
                    let Some(kind) = crate::native::key_kind(&key_type) else {
                        return Err(refusal(format!(
                            "a map lookup in `{}` of a map keyed by `{}`, which this back end has \
                             no comparison for",
                            function.name,
                            key_type.written()
                        )));
                    };
                    let key_slots = crate::native::slots_of(module, &key_type);
                    let value_slots = crate::native::slots_of(module, &value_type);
                    let (Some(from), Some(source), Some(target)) = (
                        slots.get(map).copied(),
                        slots.get(key).copied(),
                        slots.get(dst).copied(),
                    ) else {
                        return Err(refusal(format!(
                            "a map lookup in `{}` of a value or with an answer never computed",
                            function.name
                        )));
                    };
                    text.push_str(&format!("    ldr x0, [sp, #{}]\n", offset_of(from)));
                    text.push_str(&format!("    add x1, sp, #{}\n", offset_of(source)));
                    text.push_str(&format!("    mov x2, #{key_slots}\n"));
                    text.push_str(&format!("    mov x3, #{value_slots}\n"));
                    text.push_str(&format!("    mov x4, #{kind}\n"));
                    text.push_str("    bl yev_map_find\n");
                    text.push_str("    add x9, x0, #1\n");
                    text.push_str("    cbz x9, 1f\n");
                    text.push_str("    mov x10, #1\n");
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    // The value's address: the handle, the entry, then the key's slots inside it.
                    text.push_str(&format!("    ldr x11, [sp, #{}]\n", offset_of(from)));
                    text.push_str(&format!(
                        "    mov x12, #{}\n",
                        8 * (key_slots + value_slots)
                    ));
                    text.push_str("    mul x13, x0, x12\n");
                    text.push_str("    add x11, x11, #8\n");
                    text.push_str("    add x11, x11, x13\n");
                    text.push_str(&format!("    add x11, x11, #{}\n", 8 * key_slots));
                    // Every value slot, not one: the miss path zeroes `value_slots` of them, and a
                    // hit path that copied one would answer half a wide value the day a map could
                    // hold one. The two paths are written for the same world.
                    for step in 0..value_slots {
                        text.push_str(&format!("    ldr x14, [x11, #{}]\n", 8 * step));
                        text.push_str(&format!(
                            "    str x14, [sp, #{}]\n",
                            offset_of(target + 1 + step)
                        ));
                    }
                    text.push_str("    b 2f\n");
                    text.push_str("1:\n");
                    text.push_str("    mov x10, #0\n");
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    for step in 0..value_slots {
                        text.push_str(&format!(
                            "    str x10, [sp, #{}]\n",
                            offset_of(target + 1 + step)
                        ));
                    }
                    text.push_str("2:\n");
                }
                Inst::MapKeys { dst, map } => {
                    // The keys come back in the order they were first written, which is the order the
                    // entries are laid out in and the order the interpreter answers (part 10 §10.3).
                    // Nothing is sorted and nothing is hashed: the block is scanned from its first
                    // entry, each key is copied into a list one slot long per entry, and two back
                    // ends answering the same map answer the same list.
                    let (Some(source), Some(target)) =
                        (slots.get(map).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a map's keys in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let copy = format!("{}.mapkeys{}_copy", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x13, [x9]\n");
                    text.push_str("    mov x14, #8\n");
                    text.push_str("    mul x15, x13, x14\n");
                    text.push_str("    add x0, x15, #24\n");
                    text.push_str("    bl yev_alloc\n");
                    text.push_str("    add x10, x0, #16\n");
                    // The count and the first entry are read again: the allocation is a call.
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x13, [x9]\n");
                    text.push_str("    str x13, [x10]\n");
                    text.push_str("    add x9, x9, #8\n");
                    text.push_str("    add x11, x10, #8\n");
                    text.push_str("    mov x12, #0\n");
                    text.push_str(&format!("{copy}:\n"));
                    text.push_str("    cmp x12, x13\n");
                    text.push_str(&format!("    b.hs {copy}_done\n"));
                    text.push_str("    ldr x15, [x9]\n");
                    text.push_str("    str x15, [x11]\n");
                    text.push_str("    add x9, x9, #16\n");
                    text.push_str("    add x11, x11, #8\n");
                    text.push_str("    add x12, x12, #1\n");
                    text.push_str(&format!("    b {copy}\n"));
                    text.push_str(&format!("{copy}_done:\n"));
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::List);
                }
                Inst::MapValues { dst, map } => {
                    // The same scan with the entry's second word: a value is the slot after its key,
                    // and the stride is both words because a map this back end lays out has one slot
                    // for each.
                    let (Some(source), Some(target)) =
                        (slots.get(map).copied(), slots.get(dst).copied())
                    else {
                        return Err(refusal(format!(
                            "a map's values in `{}` of a value never computed",
                            function.name
                        )));
                    };
                    let copy = format!("{}.mapvalues{}_copy", entry(&function.name), dst.0);
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x13, [x9]\n");
                    text.push_str("    mov x14, #8\n");
                    text.push_str("    mul x15, x13, x14\n");
                    text.push_str("    add x0, x15, #24\n");
                    text.push_str("    bl yev_alloc\n");
                    text.push_str("    add x10, x0, #16\n");
                    text.push_str(&format!("    ldr x9, [sp, #{}]\n", offset_of(source)));
                    text.push_str("    ldr x13, [x9]\n");
                    text.push_str("    str x13, [x10]\n");
                    text.push_str("    add x9, x9, #16\n");
                    text.push_str("    add x11, x10, #8\n");
                    text.push_str("    mov x12, #0\n");
                    text.push_str(&format!("{copy}:\n"));
                    text.push_str("    cmp x12, x13\n");
                    text.push_str(&format!("    b.hs {copy}_done\n"));
                    text.push_str("    ldr x15, [x9]\n");
                    text.push_str("    str x15, [x11]\n");
                    text.push_str("    add x9, x9, #16\n");
                    text.push_str("    add x11, x11, #8\n");
                    text.push_str("    add x12, x12, #1\n");
                    text.push_str(&format!("    b {copy}\n"));
                    text.push_str(&format!("{copy}_done:\n"));
                    text.push_str(&format!("    str x10, [sp, #{}]\n", offset_of(target)));
                    representations.insert(*dst, Representation::List);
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
///
/// The code is `YEV5028`, "a construct the native back end does not compile yet", and the phase is
/// the lowering: the thing refused is a construct in the program, often before any assembly text
/// exists. It was `YEV6005` with `Phase::Assemble` - the assembler's "a line is a label, a directive
/// or an instruction, and this one is none of the three" - at all 84 sites, which told whoever read
/// a refusal that their program was a broken line of assembly. The x86-64 back end raises
/// `YEV5028` with `Phase::Lower` for the same class, so the two agree now.
fn refusal(message: String) -> Diagnostic {
    Diagnostic::new(
        crate::diagnostic::Phase::Lower,
        crate::lower::NOT_COMPILED,
        message,
        crate::span::Span { start: 0, end: 1 },
    )
}
