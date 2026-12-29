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

The rendering of the module itself - a header a function, a header a block, one line an
instruction, the terminator last - is the second half of this form and is not written
yet.
