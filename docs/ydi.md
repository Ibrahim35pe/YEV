# YDI — YEV's debug information

Part [31](spec/31-independence-and-native-toolchain.md) §31.7 asks for a native debug information
format that YEV owns (YEV-IND-25) and says what it must link (YEV-IND-26): file names, lines, scopes,
variables, types, symbols, instruction locations and task information. This is that format. It is
YEV's reference model; an exporter to a standard format is a later reader of it, not a definition of
it (YEV-IND-28).

## Where it is

A debug build writes it beside the program: `yev build program.yev --profile debug -o program`
writes `program.ydi`. The release profile writes none, because it carries no line table (part 16
§16.4).

The file describes the object a debugger stops in, so it is written after the assembler has run and
before the linker does. That is not a detail of ordering: the offsets in it are the object's own,
read back from the assembler's symbol table, and the compiler's assembler and `as` do not put a
branch at the same address — `as` shortens a jump it can reach and the compiler's fixes every jump
at five or six bytes, so on one program of two functions 63 of 64 slot labels land at a different
offset under each. A file written before the assembler ran would describe a placement nobody runs.
The cost is stated rather than hidden: a build whose assembly the assembler refuses leaves no `.ydi`
beside it, because there is no object for the file to describe.

## Why it is a file beside the program and not a section in it

§31.7 asks for a format YDI owns; it does not say the format travels inside the object. A section
would be the second carrier of the same grammar, and it is a later increment: the assembler and the
linker would both have to carry it, and reading it back would mean unwrapping the section from the
object and rewriting the object to hand the text to a reader. The file needs neither, and it is what
a debugger, a profiler and a crash reader open today. When the section arrives it carries this
grammar unchanged; it does not become "nearly a section" in the meantime, and this file is not a
stopgap that a later increment quietly redefines.

## Reading it

`yev ydi <program>` reads the file beside a program and prints what it says: the source, and each
function with its instruction count, the range of source lines its table covers, how many scopes it
has and how many names it binds. `yev ydi
<file.ydi>` reads a file directly. The command makes the same parse a debugger would, so a file it
prints is a file a reader can read, and a file it refuses is refused with the line's own reason.

## What it says

One fact per line, text, so a debugger, a profiler and a crash reader can all read it and a person
can too. This is a whole file, from the program `docs/ydi.md` was written against:

```yev
fn add(a: Int64, b: Int64) -> Int64 {
    return a + b;
}

let x: Int64 = add(2, 3);
print(x);
```

```
YDI 5
file "program.yev"
function "add" 5
line 0 0
line 3 2
scope 0 -
region 0 0
variable 1 0 "a" "Int64"
variable 2 0 "b" "Int64"
frame 32 16
place 1 -16 1
place 2 -24 1
place 3 -32 1
at 1 46 8
at 2 54 8
at 3 62 18
at 4 80 29
function "main" 7
line 0 0
line 1 5
line 4 6
scope 0 -
region 0 0
variable 3 0 "x" "Int64"
frame 48 16
place 1 register
place 2 -24 1
place 3 -32 1
place 5 -40 1
at 1 50 7
at 2 57 11
at 3 68 69
at 4 137 14
at 5 151 8
at 6 159 27
```

- `YDI <version>` is the first line and the only header. The version changes when the meaning of a
  line changes, and not when the compiler's version does. This is version 6: version 5 carried one
  `variable` line per name and version 6 carries one per binding, so a reader that knows version 5
  refuses a version 6 file rather than reading its extra lines as something else. This is version 7: version
  6 carried one `variable` line per binding and version 7 adds the binding slot to that line, so a version 6
  reader refuses a version 7 file. A reader refuses any version it does not write, and says which it knows
  and which the file claims.
- `file "<path>"` names the source the program was written in, as the compiler was given it. A path
  holding a quote, a backslash, a tab or a newline is written escaped (`\"`, `\\`, `\t`, `\n`) so it
  reads back as the path it was.
- `function "<name>" <slots>` names a function and says how many instruction slots it has, in the
  order the functions were written. The name is the source's own — `add`, where the object's symbol
  is `yev_add` — because this file describes the program a person wrote, and a reader that wants the
  symbol maps it the way the back end does.
- `at <slot> <offset> <bytes>` gives a slot's place in the function's code: the offset from the
  function's first byte and the length. The numbers are the object's, read back from the assembler's
  symbol table; the section on where a slot's bytes are says what they mean and how a stop turns
  into a slot.
- `line <slot> <source>` gives the source line a slot was written on. It appears only where the line
  changes from the slot before it, so a table is a list of runs and not one line per slot. Source
  lines are counted from 1, the way an editor and the compiler's own diagnostics count them.
- Slot 0 of every function is the frame the back end writes, and its line is `0`: the frame belongs
  to no line a person wrote. A function's parameter copies also have no line of their own, so they
  share the frame's entry. The module's instructions are slots 1 upwards, so a module instruction's
  slot is one more than its position in the function.
- A source line of `0` means exactly that and nothing else: it is the frame, or a copy of a
  parameter. No other slot has it. A reader that prints a location for such a slot says the
  program's own frame and not line 0.
- `scope <id> <parent>` is the scope tree, one line per scope, in creation order: id 0 is the
  function's own scope and says `-`, and every other scope names the scope it is written inside. A
  scope is a region of the source — a function's body, a block, a loop's body — and it is the unit a
  name is bound in.
- `region <slot> <scope>` is a run over slots the way `line` is a run over lines: from that slot
  until the next `region` line, the instruction belongs to that scope. Slot 0 is the frame, which is
  the function's own code, so every function's first region is `0 0`. The runs cover every slot: a
  slot in no block's scope does not exist, and a reader never has to decide whether a missing run
  means the function's own scope or a hole.
- `variable <slot> <scope> <name> "<type>"` is one binding: the scope it was bound in, the name, the
  type as the source writes it, and the slot of the instruction that defines the value. A name assigned
  more than once has one line per binding, in the order the program binds them, because a name a loop
  reassigns holds a different value on every pass: `var n = 0;` and `n = n + 1;` inside a loop is two
  lines naming two slots, and a reader that kept only the first would lose the name after one pass. The fifth
  field is the source line the name was bound on: a binding has no instruction of its own, so no slot can name
  it, and `let after = at;` emits nothing at all. That is what tells the copy from `at` itself, which is one
  value in one slot and two bindings. A value this
  function defines no instruction for is `-` in the slot, which is a stated absence and not a guess.
  Today the shape that produces `-` is a module-level binding read inside a function, and the
  lowering refuses that with `YEV5016` rather than compiling it, so the language cannot make the
  case yet: a reader should not go looking for it, and this paragraph changes when the refusal does.

## What a name resolves to

At a stop on slot `s`, a name resolves to the binding of that name whose scope is the innermost one
containing `s` and whose defining slot is at or before `s`; of two bindings in one scope, to the
later of those that have run. The slot condition is not decoration: a block that binds a name again
does not answer for the code before its binding, so a stop at the block's first instruction resolves
to the outer binding, not to the one the block is about to make. A name shadowed in an inner block
wins from the binding on and stops winning after the block, which is the case a flat list of names
cannot express and the reason the scopes are carried at all. The scope of a slot is the `region` run that
covers it; a binding's slot is the instruction its value was defined by, so a debugger that has the
stop's slot and the module's instructions has everything this file promises.

What it does not promise is the frame slot a value lives in: the layout is decided after the module
exists, so a reader that wants an address reads the next section.

An instruction with no source line after one that has a line is not a case this format describes.
Only the frame and a function's parameter copies have no line, and both come before the body, so a
lineless instruction later in a function is a defect in the lowering and not a choice the writer can
make: the writer refuses the file and names the function and the slot, and `yev build` reports it
instead of writing a file no reader could read. The reader refuses such a table too. A writer that
gave the instruction the line before it would say it belongs to a line nobody wrote, which is the
same defect this file refuses for the frame.

## Tasks

A `spawn` starts a task and the child runs to completion inside the instruction the `spawn`
becomes, so the run continues after it and there is nothing to switch to; a `join` is not an
instruction at all, because the task it names has already finished. What the file says about that,
and what it does not:

- `task <slot> <function>` names a spawn site and the function a task started there runs. There is
  one line per site, in slot order, and a function that spawns twice has two.
- The line names a **site and not an instance**. A `spawn` in a loop starts many tasks from one slot,
  and a recursive one can be live at several depths at once; two instances of one site are
  indistinguishable in this file, which is right, because the file describes the code. The instance
  identity is the runtime's counter, read at run time.
- The line carries no parent, deliberately. A parent is a run-time fact: a function spawned from two
  places has a spawn site inside it with two possible parents, and a file written before the run
  could print only one of them and be false for the other. The parent of a running frame is the
  identity in the frame that called it, which the frame's word answers exactly, recursion included.
- The task a frame runs in sits at -8(%rbp), the frame's first word, written by the prologue from
  `yev_task` for every frame, the root's included. Every value's place is below it, so a reader that
  reads that word reads an identity and never a value. The number is the emitter's own constant
  (`native::TASK_WORD`), and a test reads this sentence and holds the constant to it, so the stated
  offset cannot drift from the code that writes it.
- The program itself is identity 0, and no task is ever given it: the counter starts at 0 and is
  incremented before it is read, so the first task is 1. A debugger shows 0 as the program's own
  frame, the root of the tree, and never as a task a line names.
- What the tree is, plainly: with eager spawn the child's frames sit above the parent's on one stack,
  so a walk reaches both and the frame word says which side of the boundary each frame is on. It is
  a chain of nested spawns seen one at a time, and there is never more than one live task. A tree of
  concurrently live tasks needs the switching increment, and this paragraph changes with it.
- A report from inside a task names the frames of the run, which with eager spawn include the task's
  parent. A task with a stack of its own would name only its own frames, and that is the same
  increment.

## Where a value lives

The frame is the back end's, not the module's: `Layout::of` computes it while a function is emitted,
so the table is what the emitter hands a reader rather than something a reader recomputes. Every
function carries it:

```
frame 48 16
place 1 register
place 2 -24 1
place 3 -32 1
```

- `place <slot> <offset> <words>` is where the value in that slot lives: its first word, counted down
  from the frame pointer, and how many words it has. A struct is one word plus its fields' words and
  an enum one plus its widest case's, so a value is not always one word. No value's first word is
  -8: that word is the task's, and every place is below it.
- `frame <bytes> <alignment>` is the frame the prologue reserves and the alignment it keeps, once per
  function. A frame is a whole number of its alignment, and every offset below is in words of eight
  bytes from the frame pointer. The frame always holds the task's word, so the smallest frame is 16
  bytes even for a function that keeps nothing.
- `place <slot> register` is a value the allocator kept in a register between its definition and its
  use. It is in no word of the frame, and the register's name is not carried: a register is reused by
  the very next instruction, so naming one would tell a reader where to look for a value that may not
  be there any more. A debugger that stops on such a value answers that it does not know; it does not
  guess an offset, and it does not guess a register.
- A place line exists for a slot whose instruction defines a value, and for no other. A slot is an
  instruction, and a return, a print or a branch defines nothing, so it is nobody's home and has no
  place line. Slot 0 is the frame's own word and has none either: the frame is what a reader
  subtracts an offset from, not something an offset names.
- The layout does not reuse a word: a value's words are its own for the whole function, so a
  breakpoint at any slot reads the value that slot defined. That is a property of this back end and
  not a promise of the format: if the layout ever reused a word, the file would need each value's
  live range, which is a new line kind, and this paragraph would change with the code rather than
  before it.

What it does not answer, plainly: the address of a value the allocator kept in a register; where the
frame's own words are, which the frame walk already answers; and anything about a value's life beyond
its words, because nothing is reused.

## Where a slot's bytes are

A stop is an address, and a slot is an instruction, so the file says where each slot's bytes begin:

```
at 1 46 8
at 2 54 8
at 3 62 18
```

- `at <slot> <offset> <bytes>` is one slot's place in the function's code: the offset from the
  function's first byte and the length. The numbers are the object's, read back from the symbol table
  of the object the assembler wrote, so a slot's offset is the address a debugger will see minus the
  function's own address.
- A slot's bytes run from its own label to the next slot's, and the last one to the label the
  emitter writes after the epilogue: the epilogue belongs to the last instruction's work, so a map
  that stopped at the last slot's own instruction would leave the tail of every function
  undescribed. The gaps cover the function with no hole and no overlap, which is the rule the file
  is held to.
- The offsets climb in slot order. Several slots can share one offset, and that is not a defect: a
  `phi` emits no instruction, so its label lands where the next slot's does. **A stop at a shared
  offset resolves to the last slot whose label is at that address** — the instruction that begins
  there is the last one's, and the object's line table has one entry for the address, belonging to
  that instruction. The earlier slots emitted nothing, so they have no address of their own.
- A stop at an address that is no label's offset — inside a slot's bytes — resolves to the slot
  whose range contains it, which is a different rule from the shared-offset one and is written here
  beside it rather than left to be inferred.
- A slot with no bytes has a length of zero and shares an offset with the next slot. A zero-length
  slot is not an address: nothing can stop in it, and a reader must not read a line-table entry at
  an offset two slots share as though it described both.
- Every jump the emitter writes has one form and one displacement width: the compiler's assembler
  picks a form from the mnemonic and the operand kinds and never from an address, so its own count
  cannot depend on distance. `as` does shorten a jump it can reach, which is why the numbers in the
  file are the object's and not the compiler's.
- The linker does not move a slot inside its function: `ld` neither relaxes a branch nor reorders the
  bytes of a section, so a slot's offset from its function's first byte survives linking. The file is
  held to that by measurement, not assumption.
- The label the last slot runs to sits after the epilogue and before anything else the emitter
  writes for that function: nothing is placed between a function's last byte and it, so the last
  slot's bytes stop at the function's real end. What follows is the depth-check helper the prologue
  jumps to, which is outside the function and is not part of any slot.
- The slot labels are local symbols and the debug object keeps them, so anyone with `readelf` and no
  compiler can check the file's numbers against the object. That is one symbol per instruction and
  one for the end of each function in a debug build — the guard program's 64 slots are 64 symbols
  plus three ends — and a release build writes no YDI and carries none of them. The symbol-count
  guard varies a function's statements and holds the table flat, so its claim is about slots and not
  about the one end label a function gains.
- What does not hold these numbers, though it reads like it does: `tests/yma-lengths.txt` pins the
  length of every form for a label at an arbitrary distance, which is the near form, and the
  round-trip frames test drops addresses on purpose because the two assemblers place a branch
  differently. Both are correct and neither measures placement.
- What the cross-check proves, said plainly because its name promises more: it assembles the text
  with `as -L`, reads the object with `elf::symbols`, and compares the result with `ydi::places`,
  which reads the same bytes with the same reader. It is not an independent check of the address —
  there is nothing for one to be, since the assembler is the authority on where a byte goes. It
  proves that `places` subtracts the function's base, orders the slots, takes the tail from the end
  label, and that the writer carries those numbers to the file without mangling them. What makes
  "the object says" mean anything at all is the separate guard that the compiler's reader and
  `readelf` agree name for name and value for value on the same file.
- The one property the object cannot define, held separately: a slot's offset has to be the start of
  an instruction, and the slots have to tile the function. `as` will place a label wherever it is
  written, including in the middle of an instruction, and its symbol table would record that
  faithfully, so the cross-check cannot see it. `every_slot_begins_at_an_instruction` asks
  `objdump -d` where the instructions start, holds every slot's first address and its end to that
  list, and holds the spans to covering the function from the first slot to the end label.
- The list it holds them to is read from a copy of the object with its symbols stripped, and that is
  not a detail: `objdump -d` starts a fresh line at every symbol it is handed, so a label two bytes
  into an instruction is reported as an instruction start and the property is true by construction.
  Measured on a two-instruction file with a label between the bytes of the first: with the symbol
  present `objdump` prints `1: cmp $0x1000,%eax` as a start; with the symbols stripped the same
  bytes decode as one instruction from `0` and nothing is printed at `1`. Stripping the copy lets the
  decoder walk the section from its first byte, so every address it reports is one it found in the
  bytes.
- What that still does not tie down: the number a slot is given. A slot's number appears in its
  label, in the `at` run and in its `line` entry, and all three are written by the same pass, so
  numbering every slot one instruction late leaves the boundary check, the tiling check and the
  cross-check all green. Tying a number to an instruction needs a fact about the address that the
  emitter did not write, and the one available is the DWARF line table `as -L` emits: it maps an
  address to a source line, and the file's `line <slot> <source>` gives a source line for a slot, so
  the two agree only if the number is the instruction at that address. That reader does not exist in
  the tree yet, so the numbering is unwatched and this file says so rather than claiming otherwise.
- What the file says about tasks is now watched by runs rather than by text: a program that spawns
  two tasks runs them in the order it spawned them, the first task a run starts is 1 and the program
  is 0, and a program that queues more tasks than the queue holds stops with `YEV5040` instead of
  writing past the arrays. The refusal was emitted and unexercised before those tests: with the
  bound taken out, the same program ends with status 0 and says nothing.
- Why the file reads the object at all, in one number that says what it counts: of the 2232 slot
  labels in the 148 corpus programs the cross-check reaches, 996 sit at a different distance from
  their function's first slot under `as` than under the compiler's own encoder. The count is of slot
  labels — a name ending in `_s` and a number — in the programs that reach a module, and it grew from
  1935 in 123 programs to 1978 in 128 because five cases stopped being skipped the day `spawn`
  stopped being refused, and to 2167 in 142 because twelve stopped being refused the day a handle was
  compiled. A label's distance is counted from its function's first slot under both
  assemblers, so the prologue, which each counts from a different label, cancels.
- every function's table opens with slot 0 at line 0, and no other entry is at line 0, so a writer
  that attributed the frame to the line the function opens on fails;
- every function the source declares is named, and its non-zero entries are exactly the lines of its
  own body, so a table shifted by one line fails;
- `main`, which the source does not declare, is named, and its non-zero entries are exactly the lines
  of the file's own statements — the check that a table naming a line nobody wrote cannot pass;
- slots rise, and no slot is past the count the `function` line gave;
- the writer refuses a module whose function has a lineless instruction after one that has a line,
  and the refusal names the function and the slot.

A table that named a line the source does not have, put the frame on a line, or missed the line a
function starts on, fails that test.

`the_file_carries_the_scopes_and_the_names_they_bind` builds one program with a function that takes
two parameters and computes a value, two bindings of the same constant in the file's own scope, and a
binding inside a nested block whose value comes from a call, and holds the three cases a name can be:

- a parameter names the slot of the copy the lowering emitted for it — slots 1 and 2 for `add`, which
  is what `Inst::Param` puts there, so a writer that pointed a parameter at `-` fails;
- two bindings of the same constant are two variables, each naming a slot the function has, and the
  test does not require the slots to differ because the format does not promise it;
- a binding inside a block names the slot of the instruction the lowering emitted for its value, and
  the region at that slot is the block's scope while the first slot's is not — which is the shadowing
  case the format exists for.

`a_name_resolves_to_the_binding_that_has_run_at_that_slot` builds a program whose block binds a
name again and walks the rule the section above states: a stop at the block's first instruction
resolves to the outer binding, a stop after the block's own binding resolves to it, and a stop after
the block resolves to the outer one again. Without the slot condition in the rule it answers with the
binding that has not run, which is the defect it exists to refuse.

`the_file_says_where_a_value_lives` builds the docs' own program, lowers it, and holds the frame to
the module: a slot whose instruction defines a value has exactly one place line and every other slot
has none — the slots come from the module, not from the file — every offset keeps its value inside
the frame, the places are in slot order, and the chain a debugger walks for a parameter is walked
rather than assumed: the name names a slot, the slot has a place, and the place is in the frame
because a parameter is copied there.

`an_instruction_with_no_line_after_one_that_has_a_line_is_refused` builds the module and hands it to
the writer, rather than writing a file by hand, because the writer is what has to hold that rule.
`the_ydi_command_prints_what_the_file_says` builds a program, reads it with `yev ydi`, and refuses a
file whose version the reader does not write.

The parse is strict on purpose: an unknown line kind, a version the reader does not write, a `line`
before the `function` it belongs to, a table that does not open with the frame's slot at line 0, a
scope tree that does not start at the function's own, a region run that does not start at slot 0, or a
scope a region or a variable names that the tree does not have is an error rather than something
guessed at.

`the_file_names_every_spawn_site_and_the_function_it_starts` builds a program with two spawns and
reads the file back: the task lines are the module's own spawn instructions, slot for slot, so a
writer that numbered a site one off or named one twice fails; each names a function the file has a
table for; and the two sites are the ones the program writes, in the order it writes them.
`a_task_line_that_names_nothing_the_file_describes_is_refused` holds the reader to the same rule
from the other side: a name the file has no table for, a site at slot 0, and sites out of slot order
are each refused with the reason. `the_record_states_the_frame_word_that_holds_the_task_and_the_prologue_writes_it_there`
reads the sentence above, takes the offset out of it, and holds it to `native::TASK_WORD`, then holds
the emitted assembly to the same number in every function's prologue and at the point a `spawn`
reads the parent's identity back — the paragraph and the emitter cannot disagree without a failure.
`a_spawned_task_runs_inside_its_spawn_and_answers_what_the_interpreter_answers` runs a program that
spawns twice and joins both, and holds the run to the interpreter's output: the two reach the same
order from different machines, so a back end that ran the child somewhere else answers differently.
`a_spawn_of_a_function_that_answers_something_is_refused_by_name` holds the scope that is still out:
a task whose function returns a value is refused with `YEV5016`, the function named, and the type it
returns named.
