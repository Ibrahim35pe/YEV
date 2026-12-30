# The core's contract

The back end emits assembly for one target, `x86_64-unknown-linux-gnu`, and this is the
contract that assembly follows: how arguments are passed, what a frame looks like, where a
value lives, and what the runtime does at a function's edges. It is written down here so it
can be held - `compiler/tests/core_contract.rs` compiles cases and reads the emitted text,
so a change to the emitter that moves a slot fails a test rather than a document.

Every claim below was read out of the emitted text of the case named beside it. The case is
built from the same file in one run, so the assembly and the claim cannot come from
different trees.

## The frame

A function's prologue is:

    push %rbp
    mov %rsp, %rbp
    sub $N, %rsp

`N` is the frame's size in bytes: every local and every temporary a function needs, one
8-byte slot each, plus the two words below. Locals live at negative offsets from `%rbp`,
and no offset is below `-N`.

The two words the prologue writes:

- `mov yev_task(%rip), %rax; mov %rax, -8(%rbp)` - the current task pointer is saved in the
  frame's first slot. A function that yields or traps reads it back rather than the global,
  so a task that switches under it does not change what its frame refers to.
- `mov yev_depth(%rip), %rcx; add $1, %rcx; mov %rcx, yev_depth(%rip); cmp $201, %rcx;
  jae yev_depth_<function>` - the call depth is counted and a call that would make it 201 is
  refused by a jump to the depth-fault stub. Two hundred nested calls are allowed, and the
  two hundred and first is not.

The epilogue is the mirror of it:

    yev_<function>_done:
        mov yev_depth(%rip), %rcx
        sub $1, %rcx
        mov %rcx, yev_depth(%rip)
        mov %rbp, %rsp
        pop %rbp
        ret

## Arguments

Arguments are passed **on the stack, in the caller's frame**, one 8-byte slot per value,
and a struct or record takes its fields' slots plus one word. The caller pushes the slots in
reverse order, so the first slot of the first argument is the one nearest the return address
and the callee reads its arguments at `16(%rbp)`, `24(%rbp)`, `32(%rbp)`, and on.

    fn sum(p: Point, n: Int64) -> Int64      // Point { x: Int64, y: Int64 }

`p` takes three slots - `x`, `y`, and the extra word - and `n` takes one, so the caller
pushes four words and clears four afterwards (`add $32, %rsp`). With `Point { x, y, z }` it
pushes five and clears forty bytes, and the callee reads `16`, `24`, `32`, `40` for the
struct and `48` for the integer. The extra word is part of a struct's value, not padding: it holds
the number of fields, and the emitted code writes it from the field count of the value
being built (`mov $3, %r11` for a three-field struct). So a struct value is its field count
followed by its fields, each in declaration order and one slot each, and the count is the
slot at `16(%rbp)` when the struct is the first argument.

The slots are pushed, not reserved and filled, which is why the caller's `add $N, %rsp`
after the call is the exact mirror of its pushes: a callee that reads past its own argument
slots reads the caller's frame, and the count in `yev_frames` (below) is what catches it.

## The return value

A function answers in `%rax`. The caller stores it where the call's value lives:

    call yev_sum
    add $32, %rsp
    mov %rax, -64(%rbp)

A function whose result type is `Unit` is called the same way and its answer is not read:
`main` is such a function, and nothing in the emitted `main` stores `%rax` after a call it
makes for its own value.

## The call record

Before every call the caller writes three words into `yev_frames` at the index of the
current depth:

    mov yev_depth(%rip), %rax
    imul $24, %rax
    lea yev_frames(%rip), %rcx
    add %rax, %rcx
    lea yev_function_name_yev_sum(%rip), %rax
    mov %rax, (%rcx)          // the callee's name
    movq $3, 8(%rcx)          // the length of that written name - "sum" is three
    movq $8, 16(%rcx)         // the source line the call is written on

Twenty-four bytes per frame, one frame per call depth. The emitter's own comment on these
three words calls it "the frame a report names: the callee, its written name's length, and
the line the [call is written on]" (`compiler/src/native.rs`, the call sequence). This is
what a trap reads to say where it happened, and it is why the depth limit is a limit on a
real array rather than a number in a counter.

## What the contract does not cover

- **Register use beyond `%rax`.** The emitter uses `%rcx` and `%r11` while it works, and
  passes a builtin's arguments in `%rdi`, `%rsi` and on (`mov -64(%rbp), %rdi; call
  yev_int_text`). The contract promises none of that: a value that must survive a call is
  in the frame, not in a register.
- **The alignment of the stack at a call.** No promise is made about sixteen-byte alignment
  at a call site, because no callee the emitter produces uses an aligned vector operation.
  A back end that did would have to add that promise here.
- **A field wider than a slot.** Every field the cases here use is one slot. What the
  emitter does with a wider one is not stated by this document, and no case measures it.
