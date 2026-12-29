# The lowering, written down

The fourth item of phase 13 is the lowering and the back end written in YEV, and it is
held to Stage 0's the way the lexer is held to its tokens and the checker to its types:
both sides write the same lines and a test compares them a line at a time. This is the
form Stage 0 writes, so that there is something exact to be held to.

## What the IR carries

A module is its structs, its enums and its functions. A function carries its name, the
types of its parameters, the type it returns, its blocks, its scopes, and the names it
binds with their types. A block carries its number, its instructions, and - one entry
for each instruction - the source line it was written on, the source range it was
written from, and the scope it was written in.

The range is the addition this form needed: a line says where an instruction starts, not
where it ends, and a lowering that emits the right instruction at the wrong place on the
right line is exactly what a diff of two lowerings exists to show.

## What the form gained, in order

1. A source range per instruction, `spans` on a block, one for each instruction. Phase
   13. Held by `every_instruction_carries_a_span_inside_the_file` in
   `compiler/tests/lowering.rs`: every instruction has a span, and every span lies
   inside the file.

## The form

`yev lower <file>` prints it: a line for the module with the counts it declares, a line
a struct and a line an enum, then a header a function naming its parameters and its
result, the names it binds with their types, and for each block a header with the range
it covers and then its instructions. Every instruction line ends with the range it was
emitted from, in bytes; the terminator is the last instruction of its block, printed the
way any other is.

A block's range is the smallest range around the instructions in it, because a block has
no range of its own in the IR - that is derived, and it is the only fact on the page
that is.

What the form does not yet do: an instruction's range is the range of the last
sub-expression lowered for it, so a compound instruction names its last operand's range
rather than its own. The form shows it - `v2 bin + v0 v1 21..22` in a program where the
sum starts at 16 - and the fix is the lowering recording the range of the construct it
is emitting rather than the last thing it looked at.
