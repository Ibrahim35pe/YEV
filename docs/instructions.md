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
