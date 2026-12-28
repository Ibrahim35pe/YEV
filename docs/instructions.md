# Where an instruction kind has to be known

A pass that matches on instruction kinds and does not know a new one does not always fail to
compile. Sometimes it quietly answers "no" to a question it was never asked, and the module it
produces is wrong in a way nothing checks. That is what happened to `Spawn`: `optimise::uncalled`
listed the instructions that name a function — `Call`, `Func`, `Closure` — and was one kind short,
so a release build dropped the body of a spawned function and left a module naming a function it did
not declare. The debug profile was correct, because it does not run that pass.

This is the list of every place that asks an instruction what it is, what it says about `Spawn`, and
which kind of failure each one would have produced. It is written down so the third instruction kind
does not have the same hole.

## The three classes

- **Refuses loudly.** The match is exhaustive over `Inst`, so a new kind does not compile. These are
  the sites that cannot be wrong, only incomplete in the sense that they must be visited.
- **Conservative.** The site lists the kinds it acts on and leaves everything else alone. A missing
  kind means the site does less than it could, never something false.
- **Silently wrong.** The site lists kinds it acts on and its answer for anything else is a
  decision it never made: "this instruction names no function", "this value is not read", "this
  block has no successors". A missing kind here produces a module that runs and is wrong. There is
  one of these today, and it is the one that broke.

## The list

| Site | What it asks | What it says about `Spawn` | Class |
| --- | --- | --- | --- |
| `yir::Inst::defined` | which value the instruction defines | its identity, one value | refuses loudly |
| `yir::Inst::uses` | which values the instruction reads | none: the function is named, not carried | refuses loudly |
| `yir::Inst::remap` | which values to renumber | its defined value only | refuses loudly |
| `yir::Inst::names_a_function` | which function of the module it names | the function a task starts | refuses loudly |
| `yir::validate` | the module's rules | names a declared function, takes no arguments, defines a `Task` of that function's result | refuses loudly |
| `native::types_of` | the type of every defined value | `Task<result>` | refuses loudly |
| `native::emit_inst` | the bytes | the identity, the frame a report names, the call, the restore | refuses loudly |
| `native::refuse` | the name a refusal gives a kind it cannot emit | an arm that is unreachable, because the emitter reaches it | refuses loudly |
| `yir_eval`'s instruction loop | what the instruction does | runs the child, with its own identity counter | refuses loudly |
| `native::registers_for` | whether a call-free gap lets a constant live in `%r11` | a spawn in the gap stops the allocation | conservative |
| `native::reads_from_register` | which arms read a value from its register | none: a spawn's destination is always a slot, because the allocator only ever chooses a constant's | conservative |
| `native::successors` | which blocks the instruction can go to | none | conservative |
| `native::stops_at_once` | whether the instruction stops the run | it does not | conservative |
| `optimise::removable` | whether an unread instruction can be deleted | no: a task has effects and can stop the run | conservative |
| `optimise::fold_inst` | whether constant operands make the instruction a constant | no | conservative |
| `optimise::propagate_in` | whether the instruction's value is a known constant | no | conservative |
| `optimise::inline_in` | whether the instruction is a call to inline | no: a task keeps its own frame, and inlining it would delete the frame the record describes | conservative |
| `optimise::uncalled` | which functions to keep | the function a task starts | **silently wrong** until it was made to ask `names_a_function` |
| `ydi::write` | which slots are spawn sites | a `task <slot> <function>` line | refuses loudly in the sense that a missed site is a line the file does not have, and the record's own test holds the lines to the module's spawn instructions |

`successors` deserves its own sentence, because its class is not as safe as the word suggests: a new
*kind* is fine, but a new **terminator** that is not in that list loses an edge. The validator
catches the missing terminator itself (a block that does not end is `YEV5001`), but nothing catches a
terminator that is listed in `is_terminator` and not in `successors`, and the emitter writes a
block's `phi` moves from `successors`. A new terminator has to be added to both, and to
`is_terminator`, in one change.

## `Join`

There is no `Join` instruction. `join(t)` reads the handle and answers `Unit`, because a task that
ran to completion inside its `spawn` has nothing to wait for. Every site in the table therefore has
nothing to say about a join, and the day a join becomes an instruction it is this table that says
where it has to be added: `defined` (it defines a value only if a task can answer one), `uses` (the
handle), `names_a_function` (no), `validate`, `types_of`, `emit_inst`, `yir_eval`, `successors` (no),
`removable` (no, it can block), and `uncalled` (no).

## What holds it

`yir::tests::every_instruction_kind_is_named_in_the_list_the_passes_are_checked_against` matches
every variant of `Inst` with no catch-all arm, so a new kind does not compile until someone writes
its arm there — which is the moment to walk this table.

`no_instruction_names_a_function_the_optimised_module_does_not_declare` holds the property that
broke: a program that calls, a program that spawns and a program that holds a function value are
optimised and handed to the emitter's validator, which refuses a module naming a function it does not
declare. Its oracle is the validator and not `Inst::names_a_function`, because a test that asked the
pass's own question would be blind in exactly the case it exists for. Removing the `Spawn` arm from
`names_a_function` makes it fail with `YEV5005` naming `work`, and that is how it was watched.

## What the encoder's form table does not have

The back end writes assembly text; the compiler's own encoder turns that text into bytes. The two
are not the same table, and the gap is where `cmp $imm32` lived for a release and where `xor $1,
%rax` lived until this commit. Two columns, because the two reasons are different:

Absent and unreachable today — no line the emitter writes needs them, and no line the emitter can
write needs them either:

- `or` with an immediate at any width. There is no `or` immediate form at all.
- `and` with a 64-bit register and an immediate, and `and` with an 8-bit register.
- `xor` with an 8-bit register (`xor al` is a form of its own and is present; `xor` R8 as a register
  operand of the group form is not).
- `sub` and `cmp` with an 8-bit register.
- `cmpq` with a memory operand and an immediate wider than one byte: only the `0x83` short form is
  in the table, where the host would write `48 81 3d ...` for a value that does not fit.
- `xor` with a 64-bit register and an immediate wider than one byte: the form added for `Inst::Not`
  is the `0x83` short one, and the host writes `48 81 f0 c8 00 00 00` for `xor rax, 200`.
- three-operand `imul` with a wide immediate: the `0x69` form is in the table and the matcher
  refuses it, where the host writes `48 69 db c8 00 00 00` for `imul rbx, rbx, 200`. The emitter
  writes only the two-operand form, so nothing reaches it today.

Each of those is a place the table would refuse a line the host assembles. None is reachable from
the emitter today; the list is here so that the next line which needs one is a known absence rather
than a discovery.

Absent and needed — the emitter writes the line today, so the encoder refuses what the back end
emits:

- `xor` with a 64-bit register and an immediate: `Inst::Not` writes `xor $1, %rax`, and this commit
  adds the form with the host's bytes (`48 83 f0 01`) as its case.

Which profile each check covers, because they do not cover the same one: the walk over the corpus
and the snippets lowers with `crate::lower::lower`, the debug profile, and `tests/yma-lengths.txt`
and the floor test lower with `lower_optimised`, which is what `yev build` uses by default. So the
walk reaches lines the measured table cannot contain. `sub -120(%rbp), %rax` is one: the emitter
writes it when it folds a difference of two values in the debug profile, no line in
`tests/yma-lengths.txt` has a `sub` with a memory operand, and the walk is the only check that ever
sees it. Its bytes are pinned in the wide-immediate table so the finding is held by more than a
parse.

Two facts that make the list load-bearing rather than decorative. `tests/yma-lengths.txt` is the
measured length of every distinct instruction line the back end writes **over the conformance
corpus**, not over the emitter's whole repertoire: `xor $1, %al` and `xor $1, %eax` are in it and
`xor $1, %rax` is not, because no corpus program reaches `Inst::Not` with a 64-bit value. So a check
that walks that file holds the corpus and would have missed the line this commit fixes. The
per-variant check that would not miss it — emit one instruction of every `Inst` variant and require
every line to parse — is not built; what holds the forms today is
`a_wide_immediate_is_encoded_the_way_the_host_assembles_it`, a table written by hand against the
forms the encoder has, each expected byte measured with the host `as`.

What the per-shape check covers and what it does not, since a check that covers two thirds and
says nothing reads as complete: it emits one sample of every variant, each with the types its
operands have, and for `Inst::Bin` one sample per operator in its integer and its float spelling, so
the mnemonics `emit_bin` chooses are covered - `{instruction} {}, %rax` for the integer arithmetic,
`{instruction} {rhs}, %xmm0` for the float arithmetic, `{instruction} %al` and `set{condition} %al`
for the comparisons. There is no `j{condition}` to cover: `Branch` writes literal `jne` and `jmp`.
Two shapes are recorded rather than covered, and the sets are asserted exactly so neither can grow
silently: `map_get` is refused by name (`YEV5028`), and `phi` writes no line because the value is
moved into its slot by the `copy` its predecessor writes.

The shapes that are not one line per variant are sampled separately, because the emitter writes a
different body for each: `Bin` per operator in both spellings, `Convert` in both directions, `Print`
per routine and a print of two values for the `yev_print_space` call written between them, a call
whose argument takes two slots, and a case that is not the first of its enum.
The corpus reaches most of those; the two the corpus does not reach are the multi-slot argument and
the non-zero case index, and those are the ones this check exists for.

`float_parse` is covered by the per-shape check and by nothing else: its sample writes the line the
emitter produces for it, while the corpus walk reaches the kind only in the lowering, because the one
program that reaches it is a program the emitter refuses. The check asserts that the kinds the record
calls covered - `float_parse`, `not`, `map` and `map_has` among them - are kinds some sample actually
wrote a line for, so a kind cannot be listed as covered with no line behind it.

The plan has bitwise operators (`docs/spec/08-functions-and-expressions.md` §8.4 lists "arithmetic,
logical, comparison, bitwise and assignment operations"), so the `and`, `or` and `xor` immediates in
the first column are coming rather than hypothetical. Each one is its own commit with its case
measured against `as`, cut when the operator that needs it lands.
