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

The range is the expression's own. `lower_expression` stamps the instruction it emitted
with the range of the expression it lowered, so `let a = 1; print(a + 2);` writes the sum
at 17..22, where `a + 2` is, rather than at 21..22, where the `2` is. A name read emits
nothing and answers a value an earlier instruction made, so it is not stamped: doing so
would move the range of the instruction that made the value to the place the name is
read, which is the same defect with the operands swapped.

What that leaves: an instruction the lowering invents - the iterator protocol a `for`
runs, a phi, a copy that carries a value into a block - has no expression of its own, so
it keeps the range of the construct that invented it. That is why the `- 1` a `for` over
a range emits names the whole statement. The guard
`a_binary_instruction_is_written_where_its_expression_is` says what holds: a `bin` whose
operands are written in different places is never written where its right operand is. It
failed 92 times in 44 of the 141 lowered cases before this fix and passes after it.

## The lowering in YEV, as far as it goes

`bootstrap/lower/lower.yev` reads the `yev ast` form and writes the form above. It builds a program
of `let` of a literal or a binary expression, and `print` of a literal, a binary expression or a
bound name, and says `uncovered` for a file whose tree is anything else rather than guessing at a
form it does not build.

It claims 14 of the 141 cases that lower: `arabic_identifiers`, `case_sensitive`, `comments`,
`const_binding`, `division_by_zero`, `doc_comments`, `escapes`, `multiline_text`, `number_bases`,
`precedence`, `print_text`, `reserved_word_neighbours`, `text_equality_reads_every_byte`,
`text_keeps_whitespace`. `compiler/tests/bootstrap_lower.rs` holds it to `yev lower` byte for byte on
those, and a second test runs every case in the corpus and requires that the program either answers
exactly the form the compiler answers or says `uncovered` - so a case cannot be claimed by accident.

The number is a measurement of the program, not of the subset it was written for. Nine were found
when the program was written for four, and five more when `Expr::Binary` was added and the program
was written for the nine. Both times the second test found cases the author had not thought of, which
is the same shape as the checker's corpus guard: a list of cases cannot catch what it does not name.

A rule the binary work added, read off a case rather than inferred: a binary is lowered left then
right and the instruction that combines them carries the range of the whole expression. A second,
found when a case was checked against the sentence above rather than against the compiler: a `print`
carries the range of the call it was emitted from and a `return` the range of its statement. Before
that fix a `print` carried its last argument's range and a `return` the range of the expression it
returned - 271 print instructions and 100 of 101 `return`s disagreed with the sentence, which is what
`a_print_and_a_return_carry_the_range_of_the_construct_they_lower` in `compiler/tests/lower_form.rs`
now holds. A text literal written as the empty text prints as `Expr::Str  1..2` with the payload
missing rather than empty, so its node has two words and not three.
