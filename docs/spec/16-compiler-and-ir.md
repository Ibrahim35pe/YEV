# 16 — The compiler, the intermediate representation and optimisation

**Status:** normative. **Merged from:** Draft §16, §16.1–§16.4.

## 16.1 The compilation pipeline

| Stage | Function | Output |
| --- | --- | --- |
| Lexer | Splits the text into tokens. | Token stream |
| Parser | Builds the syntax tree. | AST |
| Name resolution | Resolves names, modules and scopes. | Bound AST |
| Type checking | Verification, inference and constraints. | Typed AST |
| Ownership and effect analysis | Ownership, lifetimes, effects and concurrency. | Verified HIR |
| YIR generation | Produces the independent YEV intermediate form. | YEV IR |
| Optimisation | Constant, intra-module and cross-module optimisation. | Optimised IR |
| Back end | Generates instructions for the target. | Object or assembly |
| Link and package | Linking, resources and packaging. | Executable or application bundle |

**YEV-CMP-01.** The pipeline stages MUST be separable, and each stage MUST have a
verifiable output. A stage MUST NOT consume the output of a stage that did not run.

## 16.2 The YEV intermediate representation (YIR)

**YEV-CMP-02.** YEV MUST have an intermediate representation that is independent of
any back end, typed and verifiable, with an SSA model at the appropriate stage.
**YEV-CMP-03.** The target decision is to lower YIR directly through the YEV Native
Backend into machine instructions and object files.
**YEV-CMP-04.** LLVM or an external tool MAY be used as a temporary bridge during
the bootstrap stage or for a verification comparison, but that is not a mandatory
part of the language specification, and YEV's semantics and public interfaces MUST
NOT depend on LLVM IR.

Part [31](31-independence-and-native-toolchain.md) fixes the final policy.

What YIR is here, exactly. A module is a list of functions; a function has a name, the types of its
parameters, the type it returns, and a list of blocks whose first block is where it starts; a block
is a list of instructions that ends with exactly one terminator. The types are `Int64`, `Float64`,
`Bool`, `String` and `Unit`, together with a struct, an enum the module declares, an optional of
one of those, a tuple of them, a list of one of them, a `Range`, a map of a key type and a value
type, a set of one of them, or a function type of them; and the instructions are a
constant, a binary operation, a parameter, a call, `print`, `copy`, `phi`, `build` (a struct from
its fields, in order), `field` (one field of a struct, by its position in the declaration), `tuple` (its values, in order), `element` (one of them, by position), `list` (its values, in order),
`length` (how many values a list holds), `at` (one value, by a position the run checks) and `append`
(a list with one more value, which is new storage), `range` (the numbers between two bounds),
`range_from` and `range_to` (the two bounds of one), `map` (its keys and values in order), `map_get`
(the value a key holds, as an optional), `map_has` (whether a map holds a key), `map_keys` and
`map_values` (a map's keys and values as a list, in the order the keys were first written), `set` (its
values in order, each value once), `set_has` (whether a set holds a value) and `set_values` (a set's
values as a list, in the order they were first written), `func` (a function the module declares, as a
value of its type), `closure` (a function together with the copies it captured) and `call_value` (a
call through a value), `some` (an optional that is there), `none` (an optional that is not, of the type it names), `is_some`
(whether an optional is there), `unwrap` (the value an optional holds, read only where `is_some` said
it is), `case` (a case of an enum from
its fields), `is_case` (whether a value is a case) and `case_field` (one field of a named case), and the
four terminators `jump`, `branch`, `return` and `trap`. `print` writes its values to the
program's output separated by a space and ends the line, which is what the source `print` does, and
a value is written the way the language writes it rather than by a second rendering of its own. Values are numbered per function in the order
they are defined, which is the SSA form this subset carries: a value is defined once, and an operand
may name only a value defined before it in the function's block order.

The validator is the stage's verifiable output (YEV-CMP-01), and every rule has its own code:

| Rule | Code |
| --- | --- |
| A block ends with exactly one terminator, and nothing follows it | `YEV5001` |
| A value is defined before it is used, and a function's parameters are all defined | `YEV5002` |
| A value is defined once, in order, and a jump or branch goes to a block the function has | `YEV5003` |
| An operation's operands have the type it takes, and a branch tests a `Bool` | `YEV5004` |
| A call names a function the module declares and passes the number of arguments it takes | `YEV5005` |
| A call passes an argument of the type the parameter has | `YEV5006` |
| A `return` has the type the function returns | `YEV5007` |
| Two functions do not share a name | `YEV5008` |
| A `phi` names one incoming value per block that enters it, defined in that block, and the phis come first | `YEV5009` |
| A struct is built from the fields it declares, and a field is read from a struct that has it | `YEV5010` |
| An enum is built from a case it declares, and a case is tested and read from an enum that has it | `YEV5017` |

A module that passes is a YIR module; one that does not is refused with the code of the rule it
breaks and the function and block it breaks it in.

A value is defined once, so a block that runs more than once carries a value out of itself through a
`phi`: the first instructions of a block, each naming one incoming value for every block that can
enter it, and the incoming value has to be defined in the block it comes from. That is the SSA form
this stage carries without a dominance check: it is what lets a loop change a variable, and the
lowering arranges the copies it needs so that the block a value comes from is the block that
defines it. What runs a module in the meantime is an evaluator over YIR, not a back end, and it is
the reference the lowering is measured against: the interpreter that runs the tree defines what a
program means, and a case whose output differs between the two is a defect in the lowering rather
than a new expectation (YEV-CMP-05). A module that is not a YIR module is refused by the validator, with the
rule it breaks, before the evaluator sees it; the evaluator's own refusals are the things only
a run can find: `YEV5011` for a name the module does not declare, `YEV5012` for arguments that are
not the parameters, `YEV5013` for a division or a remainder by zero, `YEV5020` for an integer outside the range `Int64`
has, `YEV5014` for a program that runs past the
step limit a run may execute, `YEV5015` for output that could not be written, `YEV5018` for a field
read from a case the value is not, and `YEV5019` for a run that reaches a `trap`.

What is lowered today, and nothing more: a function whose parameters and return type are written
and name `Int64`, `Bool`, `Float64`, `String`, `Unit`, a struct or an enum the module declares, an
optional of one of those, or a tuple of them; integer, float, boolean and string
literals; `+ - * /` on `Int64` and `Float64`, `%` on `Int64`, and `+` on two strings, which joins
them; `==` and `!=` on two values of one type, and `<`, `<=`, `>` and `>=` on two numbers, with `>`
and `>=` written as the `<` and `<=` they mean; `!` on a `Bool`; `&&` and `||`, which read the left
side first and the right side only when the left does not decide the answer; `as` between `Int64` and `Float64`; `print`; a call to a
function of the module;
`return`; `let`, `var` and an assignment to a `var`; an anonymous function, lifted into a function
of the module and a `closure` value that carries the copies it took where it was written; a copy of a
range of a list, `subsequence`, which is a list of its own with the bounds checked when the program
runs; `if`/`else`; `while` with `break` and
`continue`; `loop`; `guard` on a `Bool`, whose `else` leaves the scope it guards; a struct built from its fields and a
field read from one; a case of an enum built, and a `match` over the cases of the value it is
written on; and a bare `{ .. }` block. A construct outside that
is refused with `YEV5016` at the place it appears, which is a limitation stated rather than a
construct dropped: what the checker accepted and the lowering ignored would be the defect this
stage exists to prevent. `print(-0.5)` is one of those refusals and not an accident: the `-` is a
prefix operator on a `Float64`, and the subset carries `-` on `Int64` only, so the program runs in
the interpreter and is refused by the lowering until the prefix `-` reaches `Float64`.

An operation takes two values of one type, and YIR converts nothing: a program that writes
`1 + 1.0` is refused by the checker, which is where the conversion it writes instead belongs. Integer
arithmetic is `Int64` arithmetic, so a result that does not fit stops the run with `YEV5020` rather
than wrapping to a number the program never computed. The interpreter computes in 128 bits so that
the overflow is visible rather than wrapped, and stops on the same programs with the same sentence:
the reference and the module answer the same thing, which is what makes the comparison a test. The
number it stops with is `YEV4078` and not `YEV5020`, because a code's range names the phase that
raises it and the interpreter's are the `4xxx` range; the sentence is one because the condition is
one. A literal
that does not fit `Int64` is refused by the checker (`YEV3015`) before either of them runs.

A division stops the run in two cases and a remainder in one, and the difference is worth stating
because it is the edge a back end gets wrong: dividing by zero stops it, for `/` and for `%`; dividing
the smallest `Int64` by -1 stops it, because the quotient is one past the largest value the type
holds; and the remainder of that same pair is 0, which does not stop it, because the quotient is what
would leave the range and a remainder is not a quotient. `%` by -1 therefore answers 0 for every
dividend, and the machine's own division instruction traps on the pair rather than answering, so a
back end that emits it must skip the division for a divisor of -1 instead of guarding only the
divisor of zero (part 31 §31.2).

A loop carries what its body changes: every name the body assigns gets a `phi` in the loop header,
one incoming value from before the loop and one from the end of the body, and the value is copied
into the block before the loop so that the incoming value is defined in the block it comes from.
A branch that changes a name carries it to the join the same way: a `phi` in the join block with
one incoming value for each branch that reaches it, copied in that branch's own block, and a branch
that returns reaches nothing and contributes nothing. A name a branch declares itself is that
branch's binding and the join does not carry it. Each branch starts from the value the name had
where the branch was written, so one branch changing a name does not change what the other branch
starts from.

A loop leaves the values it carried in the block after it, each named again there, so a loop
inside a loop or inside a branch lowers the same way: what the inner loop leaves is defined in the
block the enclosing join or back edge takes it from. `break` leaves the loop and `continue` goes back to its test; each carries the
values the loop keeps, so the block it jumps from is a predecessor of the block it lands in, and
the exit starts with a phi that takes one value from the header's test and one from each `break`.
`for` is refused, and so is `defer`, a `guard` whose condition is not a
`Bool`, and a `guard` whose `else` falls through instead of leaving.

A `loop` is that shape without a test: its header names the values the body changes and goes
straight into the body, a `continue` goes back to the header, and the block after it is entered by
its `break`s alone. A `loop` with no `break` therefore never reaches the code written after it, and
it leaves the block it was written in ended, which is what makes a function whose body is a `loop`
that only returns a function that returns on every path.

A `case_field` names the case it reads, because a validator cannot know which case a value holds:
what it can check is that the named case declares that field with that type, and that the value has
the enum's type. Whether the value really is that case is known only when the program runs, so the
run checks it and stops with `YEV5018` where a hand-built module reads a case the value is not.

A list is a type of its own, written `List<T>`: `[1, 2, 3]` is a value of `List<Int64>`, and `[T]` is
not a type the surface accepts (`YEV2007`). What it is in YIR is decided here rather than left to the
back end: **a list is a handle to storage the module owns, and the module never changes storage it
has handed out.** What a handle is at run time is the target's and not the IR's: the reference
evaluator holds a shared handle to storage it never changes, and a target that encodes a handle as a
number naming a block of storage is free to, because the contract is the immutability rather than the
representation. An instruction that adds an element answers a handle to new storage, so two names
that hold "the same" list cannot see each other's changes, which is the value semantics the language
states as a rule a program may rely on (part 07 §7.2, YEV-TYPE-23). The alternative — a list as a
value with its length and elements in a register — was rejected because its size is not known when
the module is written, and a first-class aggregate of unknown size is a target's decision forced into
the IR. A map is the same shape with a key beside each value. The storage is what the target allocates
and frees, and the
lifetime of a handle is a property of the values the module defines, which is what the validator
can check: a handle is used only where a list of that element type is wanted, and a position is read
only from a list, with the run stopping where the position is past the end.

The four instructions a list has are `list`, `length`, `at` and `append`, and the surface reaches
each of them: `list` from a list literal, which carries the element type so that `[]` written where
the type is known is a list of no values and `[]` written where nothing names its element type is
refused; `length` from `len(items)`; `at` from `items[i]`; and `append` from `push(items, item)`,
which answers a handle to new storage and leaves the list it was given as it was (the rule part 07
§7.2 states as YEV-TYPE-23). A `for (item in items)` loop is not an instruction of its own: it is
written as the `while` it is, over `length` and `at`, with the iterable read once before the first
turn and the counter advanced at the top of the body, so a `continue` advances it. A `Range` is a value of the IR's own, built by `range` from its two
bounds and read by `range_from` and `range_to`, so a program that holds a range in a `let` or takes
one as a parameter walks it the same way a loop head does: `for (i in range(from, to))` and
`for (i in r)` are the same loop, with the bounds read once before the first turn and the counter
starting one below `from`, so the loop counts the numbers themselves rather than positions of
storage. A map is a handle to storage the module owns, on the same terms a list is: `map` builds it from its
keys and values in order, a key written twice keeps its first position and its last value, and no
instruction changes storage a module has handed out. Its keys are read with `get`, which answers a
`?V` because a missing key is ordinary, with `has`, and with `keys` and `values`, which answer lists
in the order the keys were first written; `length` counts a map's entries. Two maps are equal when
they hold the same entries, whatever order they were written in, which is the equality the language
gives a map (part 07 §7.9). The surface reaches all of that: a `[key: value, ...]` literal, `get`,
`has`, `keys`, `values` and `len`, and a `for (k in map)` loop walks the keys as the list `keys`
answers, so it is the loop over a list with the keys as its items. A set is a map's shape with no value beside the
key: `set` builds it from its values, a value written twice is kept once in the position it was first
written, `set_has` asks whether it holds a value, `set_values` answers its values as a list, `length`
counts them, and two sets are equal when they hold the same values whatever order they were written
in. The surface reaches it through a bracket literal written where a set is wanted, `has`, `len` and a
`for (v in set)` loop, which walks `set_values`. A function type is a type of the IR's own, `(A, B) -> R`, and it never carries a capture set:
captures belong to a value, not to a signature. Every function value has one shape at run time, a
function and the copies it captured, so `call_value` calls one kind of thing rather than two. A named function named as a
value is built by `func`, which carries no captures. A lambda is built by `closure`: the lowering
writes it as a function whose parameters are the captured values followed by the lambda's own, and
the value carries that function's name and the copies, in the same order.

The lift copies the value of every name in scope where the lambda is written, in a fixed order, and
that is a decision rather than an implementation detail: it does not work out which names the body
reads. The reason is that an unread copy is invisible, since a copy is a value nobody reads and the
language does not observe it, while a name the body reads and the lift missed is a program that runs
in the interpreter and fails to lower, which is the split between the two paths this stage exists to
prevent. A later phase will be tempted to compute the free names properly, for the size of a lifted
signature; that computation is a second, silent rule about which names exist, and the cost of getting
it wrong is a wrong answer rather than a larger module. It is also the rule the checker already holds
a lambda to when it refuses one written beside a `File` or a `TaskGroup`, where any capture at all
would take the resource out of the scope that owns it. `call_value` passes the captures first and the call's arguments after them, and
the validator refuses a name the module does not declare, a function whose signature is not the type
the value states, captures that are not the lifted function's first parameters, a call through
something that is not a function, and a call whose arguments are not the function's parameters. What is not reached is refused at the place it appears (`YEV5016`) with the
construct named: a generic function, an `as?`, a `where` clause and a `requires` or `ensures`
clause, each until the phase that carries it.

A `panic` is an instruction, and so is the stop an `assert` reaches when its condition does not hold:
`panic` ends the block with the message the program built, and the report it produces is the
interpreter's sentence, word for word — what failed, what the program said, and every call in
progress with the line its call is written on (part 12 §12.8). That is why `call` carries the position
it is written at, and a call through a value carries it for the same reason: a report that named the calls but not their lines would be a different report from
the one the interpreter gives for the same program. The calls travel as frames — a function and a
line, innermost first — and one renderer turns them into that sentence, the same function the
interpreter's own stop calls: the punctuation of a report belongs to the language, so a back end that
emits native code calls that renderer instead of writing the parentheses again (part 12 §12.8). A
module built without a program's text names the calls and not the lines, and that is a module without
a source rather than a language that reports less.

A run of either layer happens on a thread with the stack the compiler gives it, so the call depth the
language documents is reached before the host's stack is: the documented depth is the language's
number, and the host's stack is not a limit the language has. That raises the ceiling rather than
removing the dependence on it, because stack use grows with expression nesting as well as with call
depth, and what the thread buys is that a legal program at the documented depth answers in a debug
build instead of taking the process down. Removing the dependence is a trampoline, which is a real
back end's job and not this one's.

A tuple is a type of its own, `(A, B)`, and a value of it is built from its values in order and read
by position: the position is checked against the tuple's type, so a module that reads a position a
tuple does not have is refused by the validator rather than reading past its values. A tuple has at
least one value: `()` is `Unit` in the source and never a tuple, so a module that declares a tuple of
none is refused rather than left for a target to decide what it means.

An optional is a type of its own, `?T`, and the lowering reaches `some(x)`, a `none` whose type the
place it is written gives it (a binding of an optional type, or an argument to a parameter of one),
and `??`, which branches on `is_some`: the branch where it is there reads the value out with
`unwrap`, the other reads the fallback, and a `phi` joins the two. The fallback is read only when it
is needed, so a `??` whose right side would stop the run does not stop it where the left side is
there. A `none` takes its type from the place it is written: a binding, an assignment, an argument to a
parameter, and a `return` in a function whose result is an optional. A `none` written where no type
reaches it is refused with `YEV5016`, and a run that reads the value of a `none` stops with
`YEV5022`. `print` writes a number, a `Bool` or a `String` and nothing else, so the validator refuses a module
that prints an optional, a tuple, a struct, an enum or a unit: a value the source could not print is
not printed by a module either.

A conversion is one instruction with the type it converts to, and it is the only conversion YIR
carries: `Int64` and `Float64`, either way. A float is truncated toward zero, and a number the type
cannot hold stops the run with `YEV5021` and the sentence the interpreter stops with under
`YEV4017`, so a program that asks for a conversion the type cannot hold answers the same both ways.
`as?` is refused, because its answer is an optional and YIR has no optional to answer with.

`&&` and `||` are branches and not one operation, because the right side must not be read when the
left side already decides the answer: the block the left side is read in branches to the join with
the answer it already has, or to the block that reads the right side, and the join's `phi` names
both. A right side whose value was made before that block was entered is named again in it, because
a `phi` takes a value from the block it comes from.

A `match` is a chain of tests. One block asks `is_case` for each arm's case in turn, and goes to the
arm that answered yes or to the next test; an arm's fields are read with `case_field` in the arm's
own block; and an arm whose guard does not hold goes on to the next test rather than leaving the
`match`. What the arms change is carried to the block after the `match` by a `phi`, one incoming
value for each arm that reaches it, exactly as a branch carries a name to its join, and an arm that
returns or breaks reaches nothing and contributes nothing. The names a pattern binds are that arm's,
so a pattern that binds a name an outer `let` already holds shadows it for that arm only. The
checker covers every case of an enum, so the block after the last test is a path the program does
not take, and the lowering makes it a `trap`: a run that arrives there stops with `YEV5019` rather
than continuing with a value no arm chose, which is where the interpreter stops with `YEV4021`.
A `trap` carries the sentence the run reports as a string, so a back end has to place that string in
the object it emits and cannot treat the instruction as free.

A struct's fields name types declared before it in the module: that is the order the lowering reads
the declarations in, and a struct whose field type is declared later is refused rather than
resolved backwards.

A `let` in a branch is a binding of that branch. The name it shadows keeps its value on the path
that did not take the branch, and the binding it introduces ends with the branch, which is what
`YEV-CMP-05` compares: a program whose branch shadows an outer name prints the outer value after
the branch, and a lowering that merged the branch's binding into the outer one would answer
something else.

§16.3's comparison is the test that keeps it honest. Each program the lowering reaches is run both
ways, through the interpreter and through the evaluator over its YIR, and the two outputs are
compared. The interpreter is the reference: a difference is a defect in the lowering, and no
expectation is moved to match what the lowering printed.

## 16.3 Optimisations

- Constant folding and constant propagation.
- Dead code elimination and dead store elimination.
- Inlining and devirtualisation within size limits.
- Escape analysis and stack allocation where safety is proven.
- Loop unrolling and vectorisation where the target suits them.
- Optional link-time optimisation.
- Profile-guided optimisation in a build structure that can be reproduced.
- Optimising the application's size and resources as well as execution speed.

**YEV-CMP-05.** An optimisation MUST NOT change the observable behaviour of a
program, and a mismatch between an optimised and an unoptimised build is a
compiler defect, not a language difference.

**What a pass may do, and what it must show.** This build has four passes, and they run in this order
over the YIR the lowering produces: constant folding, constant propagation, folding again, inlining,
and dead code elimination. Folding replaces an instruction whose operands are all constants with the
constant it computes. Propagation replaces a `phi` whose incoming values are all the same constant,
and a copy of a constant, with that constant, which is what lets the second fold see a value a `phi`
and a copy had hidden. Dead code elimination removes an instruction nothing reads, and only when that instruction
has no effect and cannot fault: a value nothing reads is a value no program can observe, while a
fault is part of what a program answers, so an instruction that could overflow, divide by zero or
leave the range a float holds stays even when its value is thrown away. A parameter's instruction
stays whatever happens to it, because a function's parameters are all defined, and removing an
instruction closes the numbering behind it, because a value is defined once and in order (§16.2).

Which instructions the last pass may remove is a deliberate list rather than a proof, and the list is
narrower than it could be. Every comparison YIR carries is on it, because a comparison answers and
cannot fault; a program's `>` and `>=` reach YIR as `<` and `<=` with the operands swapped (§16.2), so
they are covered by the same rule and no comparison is left out. What the list keeps is the
arithmetic, the indexing, the unwrapping, the conversion that can leave the float range, and the reads
of a case field and a map key: each of those can stop a run, and where a run stops is part of what it
answers. A later pass that moves one of them onto the list is tightening a decision taken here, not
correcting an oversight, and the corpus is what says whether it may.

**Inlining moves a report, so it inlines nothing that can report.** A call is replaced by the body of
its callee only when the callee is a function of one block of at most eight instructions, none of
which can stop the run and none of which has an effect, and only when the callee is not the caller
itself. The size limit is what keeps the copy smaller than the call it replaces; the rest is the rule
this part is about. The sweeps run until one changes nothing, so a call to a function that only became
inlinable after its own callees were inlined is inlined too, rather than waiting for a second build.
What that leaves eligible in practice is narrower than the rule suggests, and it is worth saying: a
body that adds, subtracts, multiplies, divides, takes a remainder or converts can stop the run, so
`fn inc(n: Int64) -> Int64 { return n + 1; }` is not inlined and neither is `n * 2`. What is inlined
is the body that answers without arithmetic — a constant, an accessor, a comparison, a copy — and the
rate for arithmetic helpers is zero, which is the fault rule working rather than the pass failing. A `panic`, a `trap`, a division by zero, an overflow, an index outside a list and
every other stop name the calls in progress, so a body that can stop the run reports a different
chain once the call that reached it is gone: that body stays behind a call. A function nothing names
any more is removed once its callers are inlined, because a body no run can reach is not part of what
the program answers; `main` stays whatever happens to it, since it is where a run starts.

The four passes obey four rules, and every later pass is held to the same four. A fold runs only where it can show the module answers the same program, and a fold that cannot
show that leaves the instruction alone. A fold must not change which faults happen or where they are
reported, so an instruction that could fault is left to the run. An `Int64` operation that could
overflow, and a division or a remainder that could be by zero, on a float as well, are exactly those
instructions: the fault is the answer there, and a fold that removed it would answer a value where
the program stops. And the suite runs every program it already runs with the passes on and with them
off and compares both answers, over the conformance corpus and not only over the tests the pass's
author wrote: a pass that changes one corpus program has found its counter-example and is wrong.
That comparison covers exactly the programs the lowering reaches, which is the right slice while the
lowering reaches a subset: a program the lowering refuses has no module for a pass to change, and the
moment it lowers it joins the comparison. A `Float64` result beyond the range the type holds is one of
the instructions a fold leaves alone, for the reason every other fault is left alone.

**What the rest of the list would need.** Link-time optimisation is not a pass this build is missing:
a project is compiled as one unit, so the whole-program view a link-time pass would buy is what the
pipeline already has, and nothing in the pipeline hides a body from another module. Loop unrolling is
the next one that would pay here, and it waits for two things rather than one: a cost model to say
which loops are worth it, and the fault-position tests that police it, because a stop inside an
unrolled iteration still has to report the line it was written on. Vectorisation, profile-guided
optimisation and the build structure that reproduces it wait for a back end and a target that make
them mean something.

### Unwind information

Part 31 §31.2 lists unwind tables with the back end's units, and the emitter describes the frame as
it builds it: `.cfi_startproc` at the function's label, the caller's frame pointer recorded at `-16`
from the canonical frame address, the frame address moved into the frame pointer from there on, and
`.cfi_endproc` where the function's code ends. The assembler turns those into the `.eh_frame` entries
a debugger or a profiler walks, so a frame is found by what the code says rather than by guessing at
the machine's state.

There are two shapes to describe, and the difference is what the canonical frame address is. A
routine that makes a frame pointer moves the address into `%rbp` once and every later offset is
counted from there, so a saved register's place does not change again while the routine runs. A
routine that never makes one has the stack pointer for its frame address, so the address itself
moves with every push and every `sub` of the stack: each push is followed by an adjustment of the
address, and a callee-saved register pushed there is described at the offset it lands on, counted
from the address as the machine stands after the push rather than from where the routine started.
A routine that neither makes a frame nor touches the stack - a leaf that returns what it was handed
- carries the entry's default row and has nothing else to describe. The stack pointer begins eight below the
address, where the return address is, so the first register a frameless routine saves is at `-16`
and not at `-8`. A routine whose code has more than one epilogue describes the stack from its start
again at each `ret`: only one run of pops executes, and the second must not be read as a further
descent.

The claim is not that the section exists, and not that an entry starts somewhere sensible.
`every_address_of_every_routine_is_described_as_the_machine_stands_there` decodes the object with
`readelf --debug-dump=frames-interp`, walks the disassembly with `objdump -d`, follows the pushes,
pops and stack adjustments the machine actually executes, and compares the table at every
instruction address of every routine: the canonical frame address, and every register column the
entry has saved, each against the slot the walk has that register in. A saved register described
eight bytes from where the machine has it is a case that fails at the address where it is wrong, so
the two frameless routines are covered by the same test as the framed ones. The weaker check that
every function has an entry at all stays as `a_built_object_carries_an_unwind_entry_for_every_function`.

The labels are the object's symbols in the text. The walk reads `nm --defined-only` and keeps a
symbol only where the letter between its address and its name is `t` or `T`, because a symbol in the
data is not a place a jump lands: every section of a relocatable object starts at address zero, so
the data's addresses are offsets into the data and an address alone does not say which section it is
in. The object the walk reads has symbols outside the text whose addresses fall inside a routine,
and the test holds both that they are there and that every address the walk takes is a symbol in the
text.

### The register allocator

Every value has a frame slot and every instruction loads it, computes and stores it, except for the
values the back end keeps in a register between their definition and their one use. There is one
register, `%r11`, and eligibility is a refusal rather than an attempt: a value is kept there only when
it is one slot wide; a constant in a block defines it; exactly one instruction in the whole function
reads it, so nothing else can reach the slot the definition no longer writes; that instruction's arm
reads a value from where the allocator put it rather than naming a slot; it stands after the definition
in the same block; nothing between the two is anything but a constant, a parameter copy, a copy, a
`phi`, a `not` or a binary operation; and nothing else holds the register at that point. Anything else
keeps its slot, which stays the home of every value. A `Float64` is refused as well, because it lives
in an XMM register and a `movsd` cannot name `%r11`.

`%r11` is caller-saved and the runtime's own routines use it — `yev_ft_decimal` answers its decimal
point in it — so "no call between the definition and the use" is the whole safety argument and not a
detail. The rule is written as a refusal because a wrong allocation is not a slow program: it is a
program that reads whatever the register last held, and the slot path is always correct.

The claim is instruction count, counted from the emitted assembly of every case the emitter accepts,
on the tree the change was cut from: 115 cases, 11,353 instructions before and 11,156 after, 197 fewer,
77 cases changed and none longer, the largest saving `text_equality_after_a_choice` at 227 to 216.
`a_constant_kept_in_a_register_is_written_once_and_read_from_there` holds the shape of the emitted
code, and `a_constant_whose_use_follows_a_call_keeps_its_slot` holds the refusal: with the
between-check disabled the debug build answers a number that is not `42` - it prints whatever the
register held when the call returned - where the interpreter answers `1` and `42`, which is what makes
the rule's absence visible rather than merely slower. The value is not quoted because it is a
leftover, not a result: it moved between two trees that differed only in the lowering's frame, and a
number that moves with the tree it was measured on is not a fact about the rule.

## 16.4 Build profiles

| Profile | Purpose |
| --- | --- |
| Debug | Full symbols, extended safety checks, fast builds. |
| Release | Performance and size optimisations, and hiding debug information that is not necessary. |
| Profile | Realistic measurement with symbols that allow performance analysis. |
| Sanitized | Runtime memory and concurrency checks in the supported environments. |
| Reproducible | Locked sources, tools and fingerprints to produce identical outputs where possible. |

Two of the five are built, and `yev build --profile <name>` takes them. `debug` lowers the checked
program and emits it without the passes of §16.3; `release` lowers it and then runs them, and is what
`yev build` does when no profile is asked for. What the two share is everything else: the same target,
the same emitter, the same arena, and the same answer for a program, which
`a_build_takes_a_profile_and_the_two_built_ones_differ_where_the_passes_do` holds by building one
program both ways, running both binaries, and counting the multiplication the folder removes. The other
three are not built, and a build asked for one is refused by name along with the ones that are:
`profile`, `sanitized` and `reproducible` each need something this back end does not have yet, an
instrumented runtime, a sanitizer, or a fingerprint of the toolchain, and naming one as built would be
the one thing a profile may not be. `a_profile_this_back_end_does_not_build_is_refused_by_name` is the
case that holds the refusal.

The line table is part 31 §31.2's debug information, and the module carries it: every instruction
records the line it was written on, with `YEV5030` as the rule that a block has one line per
instruction — or none, for a module built by hand with no source to point into — and a debug build
writes `.file` and a `.loc` whenever the line changes, which the host's assembler turns into
`.debug_line`. The claim is not that a table exists, because `readelf` prints rows whether the lines
are right or not: `a_debug_build_maps_an_address_back_to_the_line_it_was_written_on` decodes the
object with `readelf --debug-dump=decodedline`, requires lines 2 and 3 by number, requires line 2's
address to be its own and to come before line 3's, and requires the release object to carry no
`.debug_line` at all. The table covers the program and nothing else: a debug build puts the runtime in a section of its own,
`.text.yev_runtime`, so the assembler ends the program's line sequence at the program's last
instruction instead of at the end of all the code, and the function's prologue is given the line the
body opens on — the first instruction in the entry block that carries a line, since a function with a
parameter opens with the copy of the parameter, which has no line of its own. Measured on a debug
build of a three-line program: the sequence ends at `0xa5`, one past the program's last instruction,
where before the directive it ended at `0xda4`, the end of all code. Two assertions hold the tail, and
both move when the directive is removed: the sequence's end must be strictly less than the end of all
the code in the object, and the row at a function's own address must name the line its body is written
on. The second is the prologue's guard, and it is written to fail in the direction the defect goes: the
emitter takes the first line the entry block carries, so the parameter copy that opens a function with a
parameter is attributed to the body's line, and a `readelf` table that named line 0 there prints no row
at that address at all. Reverting the choice fails it with `left: None, right: Some("1")`. `readelf` shows the first row at `yev_main`'s own address, so no runtime routine is
attributed to a line of the program. Three mutations are caught by name: every `.loc` written as line
1, one `.loc` per block instead of one per line, and a release build that carries the table too. The passes carry
the lines with the instructions they keep, which is a rule with teeth: the first version dropped
instructions and left their lines behind, and the validator refused the module.

A build takes one file, so the table carries one `.file` directive and the per-file restart of line
numbering — a project's second module counts its lines from its own first line — is exercised nowhere
today. When a project becomes buildable, the emitter has to write one `.file` per module: with the
single directive it writes now, every line of the second module would be attributed to the first.

## 16.5 The implemented subset

The bootstrap compiler implements the pipeline as far as the typed tree: lexer, parser, the
expansions of part 14, name resolution, the type and ownership checks, and the interpreter that
runs the program. Phase 11 adds YIR: the representation and its validator (`compiler/src/yir.rs`),
a run of a module (`compiler/src/yir_eval.rs`), `phi` for the values a loop carries, and the
lowering of the checked tree for the subset §16.2 names (`compiler/src/lower.rs`). The
optimisation passes and the native back end come after the lowering, each as its own increment,
and the interpreter is the reference every later stage is measured against: a program that runs
both ways has to answer the same thing, and a difference is a defect in the lowering.

The native back end (`compiler/src/native.rs`) emits assembly for `x86_64-unknown-linux-gnu`, the
target part 31 §31.2 fixes, and the host's assembler and linker turn it into a file that runs — a
stopgap, not the design, because part 31 §31.3 to §31.6 give YEV its own assembler and linker in a
later phase. What it compiles so far is the heap-free subset: `Int64`, `Bool`, `Unit` and `String`,
the arithmetic and comparisons on the numbers, calls, branches, `return`, `print` of an `Int64`, a
`Bool` or a text, and `==` and `!=` on two texts, with a division by zero and an `Int64` that leaves
its range stopping under the interpreter's codes and in its words. The four operations and the four
comparisons on a `Float64` are the machine's own `addsd`, `subsd`, `mulsd`, `divsd` and `ucomisd`, and
the type's rule is the module's rule: a divisor of zero stops the run with `YEV4016` before the division,
so no infinity is produced, and a result that leaves the range stops it with `YEV4017`, each in the
interpreter's sentence. `NaN` is a value the type does not have (part [07](07-types-and-values.md)
YEV-TYPE-20), so the parity test the comparisons carry for an unordered pair is a rule no run reaches
today; it is written for the day a construct can produce one. `float_arithmetic_and_comparisons` holds the
four operations and the four comparisons through `print` of a `Bool`, and its operands arrive as
parameters so that the lowering's fold cannot answer them in place of the emitted instructions - a case
built from constants reaches none of them, which is what makes the case a test of the back end rather than
of the folder. `a_float_division_by_zero_stops`, `a_negative_float_division_by_zero_stops` and
`a_zero_over_zero_stops` hold the division rule.

A `Float64` is printed: `yev_print_float` writes the shortest decimal that reads back as the value,
positional, with no exponent and no trailing `.0`, and `-0.0` as `0` (part 07 YEV-TYPE-20). The
routine is the same algorithm the interpreter runs in `compiler/src/float_text.rs`, and it is held
to two comparisons of different weight. The anchor is the host's own shortest round-trip text
(`f64::to_string`, with `-0.0` as `0`): a mistake would have to fool YEV's algorithm and the host's
at once to pass it. The second comparison is the two paths against each other, which catches a back
end that has drifted from the interpreter but not a mistake the two share, so it is the weaker of the
two and is kept because a drift between the paths is the defect this stage keeps meeting.
`a_few_thousand_patterns_are_written_as_the_host_writes_them` is the gate: the ends of the type, both
zeros, the powers of ten from 1e-320 to 1e308, the whole-number boundaries, the two binade bottoms the
widening decides, and a seeded sweep of two thousand bit patterns.
`two_hundred_thousand_patterns_are_written_as_the_host_writes_them` is the long sweep, marked
`#[ignore]` and run once per increment with `--ignored`: it is slow because assembling and linking is
slow, and the property does not change between increments. The interpreter's own seeded sweep is the
same: `a_seeded_sweep_of_bit_patterns_agrees` keeps two thousand patterns in the gate and
`two_hundred_thousand_patterns_agree` is the ignored long one, so `tools/check.sh` stays a command
that runs in one sitting — it takes about half a minute on a warm tree. The ignored ones are run by a
job of their own: continuous integration runs `cargo test -- --ignored` on every push to main, which
is the mechanism and not an intention, and it is why the gate can stay short without the sweeps being
forgotten. The job runs ten thousand values of each sweep, named by `YEV_SWEEP_PATTERNS`, and not the
full two hundred thousand. The cost of the full one is measured, and the machine is named with
every number, because two machines disagree about it by a factor of two: a hundred thousand values
cost 32.7 s through the interpreter's formatter and 39.3 s through the emitted one in a debug build
on the continuous integration runner, and 65.9 s and 79.2 s for the same count on the machine this
was written on. The full two hundred thousand is therefore about a minute of sweeping per formatter
on the faster machine and about two and a half on the slower one, which is why the job runs a
bounded share of it and the full count is left to the local run. The two figures turned out not to be
two classes of machine after all: the same tree measured again on the other sandbox reproduced 32.79 s
and 39.36 s, so the slower pair was a slower instance of the same kind of machine, and the numbers
differ by what the instance was doing rather than by what it is. The full count stays in the tree and is what the local per-increment run uses.

The lowering's cost is held by a shape and not by a benchmark:
`the_lowering_is_not_quadratic_in_the_size_of_the_program` lowers a program of eight thousand
statements and requires it inside two seconds. Measured on the tree this was written against, that
program lowers in about twenty milliseconds; with the line lookup counting newlines from the start of
the file it took 18.7 seconds, and that failing run is the message the reverted lookup produces. The
bound is therefore about a hundred times the cost of the shape that is right and nine times below the
cost of the shape that is wrong, which is what makes it a guard rather than a measurement of the
machine. Each mutation of the routine is caught by a
value chosen for it: a lower bound moved by one names `0.30000000000000004`, the even/odd closure
inverted names `1e23`, the widening below a binade bottom dropped names the binade bottom itself, the
search one digit early names `-2.5` and one digit late names `1.0`.

The cost of this formatter is a real property of this back end and it is a number rather than a
claim, measured on the tree this was written against. The cost tracks the length of the value's exact
decimal expansion, not its magnitude, so the cheapest case and the worst case are both named. A
thousand prints of `1.0e308`, whose expansion is three hundred and nine digits of which the shortest
form is one, take about 8.5 ms: 8.5 microseconds a print. A thousand prints of `1.0e-323`, the
smallest subnormal, whose expansion runs to the far end of the type, take about 95 ms: 95
microseconds a print, eleven times as much. A table-driven algorithm costs a few hundred nanoseconds
either way, and that difference is the price of doing this exactly rather than from a table. The phase
that replaces the arena (phase 15, core and runtime) is where this is replaced too, and when it is
replaced both implementations move together, because two implementations of one rule that disagree is
the failure this stage keeps paying for. Each mutation of the emitter is caught by a case that
names it: `addsd` written for `subsd`, a comparison's operands swapped, the parity join inverted on `!=`,
and the divisor's guard removed. A text is a handle to bytes the
module owns: a literal is emitted in `.rodata` with its length in the eight bytes in front of it, so
`print` writes the length and then the bytes and equality compares the two lengths and then the
bytes, and nothing is allocated. `read_bytes` reaches the back end too, and it is the first construct there that makes a syscall of
its own: the runtime opens the path the program named, reads it into a scratch run of a mebibyte that
every call reuses, closes it, and answers `none` when the open fails or a run of the file's bytes
when it does not. The scratch run is not the arena's: a program that reads a project's files calls
this hundreds of times, and a mebibyte of the arena per call would stop it at the seventh. What the
arena holds is the answer, a list with one slot for each byte of the file. A
file larger than the mebibyte a call holds stops the run with `YEV5034` rather than answering part of
it, and that ceiling is this back end's the way the arena is. A file of exactly that many bytes is
read: the call looks for one more byte than it holds, and only a byte that is there stops the run. The
answer is a list with one slot of eight bytes for each byte of the file, so a file small enough to
read can still be too large to answer, and that stop is `YEV5035`, which names the file's size. Two
ceilings, and a stop names the one it hit rather than reporting the arena from inside the allocator. The path is copied into the arena and
terminated there before the open, because a text in this language carries its length rather than a
zero after it. Phase 13 added it as the second prerequisite of its second item.

All three text operations reach the back end now, and the difference between them is what each one
costs. `text_length` is one load: a text's length is the eight bytes in front of the handle.
`text_byte` is that load, a check of the position against the length, and one load at the position.
`text_slice` is the two bounds checked against the length, each cut checked against the shape of the
bytes, and then a new run in the arena with its length in front of it, because a text's bytes are its
own and a slice of it is a text. Each stop carries the interpreter's sentence - `YEV4052` for a byte
outside the text, `YEV4050` for a range outside it, `YEV4051` for a cut inside a character - so a stop
reads the same on either path. Phase 13 added all three because the compiler's own lexer cannot be
written without them, and they are stated in part 13's row as prerequisites of its second item rather
than as items of their own. Concatenation reaches the back end now, through `yev_text_join`: two handles
in, one new run in the arena out, holding the answer's length in front of the two runs, and nothing
freed, so a join costs eight bytes and both texts - part 20 §20.2 states the number of joins one run
can make before the arena stops it, measured. The operands are untouched. A join the optimiser can see
through is still folded before the emitter meets it, which is why the probe that holds the subset's
row joins two texts it cannot, and why the row's test also asserts the module calls the routine: a
folded join would pass the row with the back end doing nothing.

Every refusal the back end makes carries a span of zero, so a report of one draws its caret on line 1
whatever line the construct is on. That is the shape today and it is named here so a later reader does
not read it as a caret defect; giving a refusal the span of the construct it refuses is work for the
increment that takes the frame apart for unwind tables, where a call's position is carried already. A value of an enum takes one slot for its case and one
for each field of that case, so building a case writes its tag and then its fields, a `match` compares
the tag, and a field is one load; a value wider than one slot is passed as its whole run of slots, and
a function that returns one is refused by name until a convention for that exists. A range is a value
of its own two bounds, so a program that walks the same range twice walks it twice, and the walk reads
the bounds each time rather than consuming them. A tuple holds its elements in order, each taking the
slots its type needs, and a copy of a value takes every slot it has, so a tuple that arrives through a
call or a binding arrives whole. A struct holds its fields the same way, and an optional is a tag with
the value after it, so a field of a struct that a case carries arrives whole too. A list is one handle to a
run of slots the program owns, its length first and then its values, and that memory comes from a fixed
arena this back end gives the program: a bump allocator over the arena, with nothing ever freed, because
a list is a value and `push` answers a new one rather than writing into the old. A run that exhausts the
arena stops with `YEV5029`, and that ceiling is a property of this back end rather than of the language,
as the interpreter's statement ceiling is a property of the interpreter (part 17 §17.4). The ceiling is a
stated stopgap with an owner, as the host `as` and `ld` are: phase 15, core and runtime, is where a real
allocator replaces it, and the arena is what a program has until then. It is proved rather than asserted:
`a_run_that_fills_the_arena_stops_with_yev5029_and_answers_nothing` fills the arena, checks that the run
stops with `YEV5029` and status 1, checks that nothing was printed before the stop, and checks that the
interpreter runs the same source to its end, and removing the allocator's bound makes that run write past
the arena and fail the test. A value is read by position by a check against the length, and a position the
list does not have stops the run with the interpreter's own sentence, so a stop reads the same on either
path: `error[YEV4026]: this list has 2 values, and this reads position 5`. `push` answers a new list
rather than writing into the one it was given: the values are copied into a run one element longer, the
new element arriving whole however many slots its type takes, and the run the operand names is
untouched, because a list is a value. `subsequence` copies a range the same way, every slot of every
value it copies, and a range the list does not have - one whose start comes after its end, or whose end
comes after the length - stops the run in the interpreter's words, `error[YEV4032]: `subsequence` copies
a range inside 0 to 2, **The cost of building a list, and the ceiling it puts on a program.** A list built one `push` at a time costs n²/2 × the entry's bytes in the arena when every push copies, because every push leaves the list it was given in the arena and nothing is ever freed; and it costs n × the entry's bytes when the list a push is handed is uniquely owned, because the push then grows that list where it is. Which law applies is decided per push, statically: a push grows in place when every assignment to the name is `name = push(name, ...)` and every read of it is either the list argument of one of those assignments, comes after the last of them, or is an argument of a call that answers the function (`compiler/src/unique.rs`). The same rule decides a text append, because a text's run ends where the arena's next allocation begins exactly as a list's does: a `+` on two texts grows the left one where it is under the same condition, and one function answers both shapes. A read passed to a call that answers the function is accepted because no assignment to the name can follow it on any path - the call returns the function's value, so the name is dead - and the callee's own accumulator binds from its parameter and copies on its first append, so nothing the callee does is visible through the caller's name. A read passed to any other call is declined, because the callee may keep the value and the caller may append afterwards; that exclusion is what makes the widening safe rather than a licence for any call argument. A push that does not meet that condition copies, and a push that does meets it only when the list it was handed ends exactly where the arena's next allocation begins - the analysis says growing in place cannot be observed, that check says it cannot overwrite anything, and a list that fails either takes the copying path.

Both laws are measured on the machine that runs the suite (Intel Xeon 6975P-C, one vCPU, through the path a reader runs), against an arena of 8,388,608 bytes. Under the copying law a table of pairs at 16 bytes an entry builds and is scanned at 750 entries and stops with `YEV5029` at 1,000, and a list of `Int64` at 8 bytes an entry builds at 1,000 and stops at 1,500 - both agreeing with n²/2 × the entry's size, 8.0 MB and 9.0 MB, so the model is confirmed at two element sizes rather than inferred from one stop. Under the growing law the same table builds and is scanned at 2,000 entries (twice the size that used to stop) and at 200,000 entries (3.2 MB of entries), and stops with `YEV5029` at 400,000. The ceiling therefore moved from about a thousand entries to a few hundred thousand, and the shape of the curve changed from quadratic to linear rather than the constant moving. The probe is `bootstrap/cost/lookup.yev` and `compiler/tests/bootstrap_cost.rs` holds the numbers. The arena is a ceiling on the address space a run may use and not a reservation of physical memory: the
block it lives in is zero-filled and demand-paged, so a program that touches a tenth of it costs a tenth
of it. This is a limitation of this back end and not of the language, and it is named rather than worked around: an in-place `push` for a uniquely owned list was the candidate increment that lifts it, and it has since been taken in the back end: the growing law above is what a compiled program costs, and the copying law remains what a push costs when the list is not uniquely owned. The interpreter still copies every push, because the instruction's flag never reached it, so the two routes have different cost laws for the same program - linear where the list is uniquely owned when compiled, quadratic when interpreted. That divergence is known and recorded rather than intended, and the interpreter's share is a named follow-on.

and this call asked for 0 to 3`. A report names the calls in progress and the line
each call is written on, and a module carries the numbers that makes possible rather than the program's
text: the lowering records the line of every call, each call writes a frame of the callee's name and that
line where it enters the call depth, and a report walks those frames innermost first. A call that recurses
therefore appears once for every time it was entered, which is what the interpreter prints, and the two
kinds of report keep the interpreter's numbers, `error[YEV4043]` for a `panic` and `error[YEV4044]` for an
`assert`. Nothing of the source is in the binary: a frame holds a pointer to the callee's written name, the
name's length, and the line number the call is on, which is a mapping and not the text.
`a_recursive_panic_names_every_frame_it_passed` is what keeps that honest - a frame written once per call
site instead of once per call answers one frame where the interpreter answers four. The evaluator over the
module reports a stop of either kind with its own number, `YEV5027`, because it reports the module rather
than the program, and the sentence it carries is the one that says which kind it was.

A map is one handle to a run in the same arena a list uses: its entry count first, then each entry as its
key and its value, in the order the keys were first written. A set is the same run with no value beside
each key. A key written twice keeps the place it was first written in and takes the value it was given
last, and a key is compared by what it holds rather than by where it is, so two texts that read the same
are one key however many handles they are. Both are built in the arena and nothing is freed, so a run that
fills it with maps and sets stops with `YEV5029` exactly as a run that fills it with lists does.
`a_key_written_twice_keeps_its_place` is the neighbour that keeps the comparison honest: a scan that
appended a second entry, or one that matched keys by handle, answers a longer map and the wrong value.
A function named by the program is a value: `yev_alloc` gives a block of three slots holding the
code to call, the callee's written name and that name's length, and the value is one handle to it, so
a function travels through a slot, a list, a map value or an optional like any other handle. A call
through a value pushes its arguments the way a direct call does, writes the frame from the block's
name and the line the call is written on, and calls the code pointer the block holds, which is why
`Inst::CallValue` carries a `line` as a direct call does: with the line left out the frame would name
a call without one. `function_values`, `call_through_a_position` and `an_optional_of_a_function_type`
are the cases that moved, and `a_panic_through_a_value_names_the_call` is the guard on the frame -
a `panic` inside a function called through a value names the callee and the line of the call, and
taking the name from the block's code slot or writing the line as zero makes it disagree with the
interpreter. A function value returned from a call through a value is answered like any other: it is
one handle, and `let g: () -> (Int64) -> Int64 = make; let h = g(); print(h(2));` compiles and
answers what the interpreter answers. What is refused by name is a value wider than one slot, such as
a struct of two fields, wherever it is returned from.

An anonymous function is the same block with the copies it captured after the count: the block holds
`[code, name, name length, capture count, capture 0, ...]`, a call through the value pushes the copies
after the arguments so they land nearest the return address, and the lifted body reads them as its
first parameters. A copy is a copy: the value is written into the block when the closure is built, so
a variable assigned after that changes nothing the closure sees, which is what
`a_closure_captures_a_copy` asks. The name a report prints for such a body is `an anonymous
function`, not the name the lift gave it, so the block carries that text.
`a_lambda_that_panics_reports_its_own_frame` is the case that holds it. Two mutations are caught by
name: writing the block's capture slots from the address of the caller's slot instead of from its
value - a capture shared rather than copied - makes `a_closure_captures_a_copy` and
`a_lambda_written_in_a_loop_captures_that_turn` disagree with the interpreter, and reversing the
order the copies are written in makes `a_closure_captures_a_copy` disagree.

The block is built in the arena, the same one a list and a map use, and nothing is freed, so a loop
that builds a closure every turn consumes the arena like a list does: 8,388,608 bytes, measured to the
byte by a loop that allocates one 3-element list a turn and runs 262,144 times, which fills it exactly.
A closure is 32 bytes plus 8 for each name its body reads from outside, and for no other name
(part 08 §8.5). Measured the same way: a lambda whose body reads nothing costs 32 bytes wherever it is
written, so the arena holds 262,144 of them, the same count a 3-element list reaches, and one whose
body reads a single name costs 40, so it holds 209,715. `a_closure_captures_only_the_names_its_body_reads`
is the case that holds it, and it is a case about the count rather than about an answer: a wider
capture set is invisible in what a program prints and visible only here. A name a lambda reads from
beyond the body around it is copied into that body first, so the body between them carries it whether
or not it reads it itself: `a_lambda_two_bodies_deep_reads_a_name_outside_both`,
`a_lambda_three_bodies_deep_reads_a_name_outside_all`,
`a_lambda_in_a_block_in_a_lambda_reads_outside_both` and
`the_body_between_reads_nothing_the_inner_one_reads` are the four cases, and threading the name
through the bodies between leaves the 32-byte cost and the 262,144 edge where they were, measured
again after the change.

A map and a set are compared by what they hold: `yev_map_equal` walks one container's entries, looks
each key up in the other with the same routine a lookup uses, and compares the value by kind - a
number or a `Bool` by its slot, a text by its bytes - so two maps with the same entries built in
different orders are equal and a value that differs is a difference. A set is the same routine with
no value to compare. A map whose value is a type this stage cannot compare is refused by name, and
the refusal names the map: `==` on a `Map<String, [Int64]>` is refused rather than answered from the
key. `a_map_and_a_set_are_compared_by_what_they_hold` is what holds the rule: dropping the value
comparison makes it answer `true` where the interpreter answers `false`, and comparing entry `i` of
one map with entry `i` of the other instead of finding the key makes both it and
`map_literal_and_lookup` disagree with the interpreter, which is the case a map built in the other
order is there for.

Comparing two values of a type wider than one slot is refused by name, and the refusal carries the type: a
list, a struct, an enum, a tuple and an optional are each refused, and the check is the type
and not the slot count: a case of an enum with no fields is one slot wide, and `Dot == Dot` on a `Shape` is
refused naming `Shape` where the interpreter answers `true`, while a struct of one field - two slots with
its tag - is refused as well. Before that guard, such a comparison was
answered from the first slot: `[1, 2] == [1, 2]` answered false where the interpreter answers true, and a
two-field struct compared equal where its second field differed. The refusal is held by
`comparing_a_value_wider_than_a_slot_is_refused_by_name`, which names a list, a two-field struct, a
one-field struct and a map, so the day content equality lands the refusal cannot be removed without
deleting a test that says so. That is the convention for the whole back end: every construct it refuses
instead of answering carries a test that names it, so a refusal cannot be lifted without a test failing
first. Every other construct is refused with `YEV5028` by name. A loop that cannot leave, a branch on the constant `true` whose false edge nothing else enters
and whose body can neither return, jump out, nor stop the run, is refused by name too: the interpreter
stops such a run at its ceiling with `YEV4042` (part 17 §17.4), and this back end does not count
statements. A body that stops the run counts as leaving, so a loop whose first pass divides by zero,
overflows an `Int64` or calls past the depth limit is compiled and stops where the interpreter stops.
The rule is syntactic, and it is a boundary rather than a promise: a loop on a run-time condition that
never goes false is not caught by it, and its native run goes where the interpreter would have stopped. A native stop carries the interpreter's
code and sentence, and it names the position a stop has when the module carries one: a `panic` or an
`assert` prints the calls in progress and the line each call is written on, from the numbers the
module records, in both profiles. What a binary cannot do is quote the source, because it holds none:
it draws no caret and prints no line of text, where `yev run` adds both. `compiler/tests/native.rs`
holds the back end to the phase's sentence over the conformance corpus, and it keeps two sets apart,
because only one of them is a property of the back end. The first is what the emitter accepts: the
cases that reach a module from `yev::native::assembly`, computed without invoking the host's assembler
or linker, so it is the same set on every machine. That set is the gate, and
`compiler/tests/native-floor.txt` is its snapshot: one line per case with the answer that case must
give, so a case that enters, leaves or changes its answer is named rather than counted, and the file
only moves by a case that agrees. The second set is what the host toolchain actually assembled, linked
and ran: every case in it is executed and compared with the interpreter on its output, its exit status
and its stop line, and a case the emitter accepts that the host refuses is a named skip carrying the
toolchain's own words, never a silent drop. The host's `as` and `ld` are a stopgap, and their version
may not decide what the back end accepts. A build leaves the assembly and the object beside the
program, `<name>.s` and `<name>.o`, and the object is a real one: phase 11's acceptance asks for a
test that links and runs it, and `the_build_leaves_an_object_file_that_links_and_runs_on_its_own`
does exactly that, with `ld` invoked by the test rather than by `yev`, and the program it makes
answering `42`.

The interpreter and the compiled program are each run in a directory of their own, as the
conformance suite runs a case, so a program that writes a relative path writes it where neither the
source tree nor another case can see it (part 11 §11.5).

The corpus holds 551 cases: 550 programs, and one file that is not UTF-8, which is a case because a
file the reader cannot decode is one of the answers it gives. The back end's share of it is measured
against the 143 that reach a module: 142 it emits, and 1 it refuses by name with `YEV5028`,
`a_loop_that_never_ends_is_stopped`, a loop whose end it cannot prove unreachable because it does not
count statements. Of the rest, 260 are cases the reader or the checker must reject, and the
conformance suite holds each to the diagnostic in its `.err` file; 148 stop at the lowering with
`YEV5016`, which is the work of parts 09, 11 and 13 and not a gap in the back end. One of the 260 is
`source_not_utf8.notutf8`: it is a case with a `.err` like any other, and it never reaches a module
because the reader refuses it. `every_case_the_corpus_holds_is_accounted_for` walks all 551 and
requires each to be one of those four, so no case disappears from both sets with nothing saying why.

A conversion between the two numbers is emitted, and its range is the type's, not the machine's.
`Int64` to `Float64` cannot fail: every `Int64` has a nearest `Float64` inside the finite range. The
other direction truncates towards zero and stops the run with `YEV4017` when the truncated value is
outside `Int64`, and the top of that range is exclusive on the float side: 9223372036854775807 is not
a `Float64`, so the nearest one above it is 2^63, and 2^63 is outside the range. A program that
converts a value the type cannot hold stops with the sentence the interpreter gives, and
`convert_a_fraction_truncates`, `convert_a_fraction_out_of_range` and
`convert_the_top_of_int64_is_out_of_range` are the cases that pin the three answers. The bound
below zero is -2^63, and it is the one a machine's own conversion answers the indefinite value for
rather than a value that fits, so it is checked like the top:
`convert_a_negative_fraction_below_the_range_stops` and
`convert_a_negative_value_computed_at_run_time_stops` stop with `YEV4017` on both paths, and
`a_conversion_that_happens_at_run_time_is_an_instruction_and_not_a_folded_constant` holds three cases
to the instruction each must leave behind, because a case built from constants reaches none of the
emitted conversions. Putting the wrong quad back for -2^63 is caught by both negative cases by name.

The conformance suite that pins this part down starts in Phase 1, and YIR with the
native back end in Phase 11, in [../ROADMAP.md](../../ROADMAP.md).
