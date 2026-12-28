# YDI — YEV's debug information

Part [31](../spec/31-independence-and-native-toolchain.md) §31.7 asks for a native debug information
format that YEV owns (YEV-IND-25) and says what it must link (YEV-IND-26): file names, lines, scopes,
variables, types, symbols, instruction locations and task information. This is that format. It is
YEV's reference model; an exporter to a standard format is a later reader of it, not a definition of
it (YEV-IND-28).

## Where it is

A debug build writes it beside the program: `yev build program.yev --profile debug -o program`
writes `program.ydi`. The release profile writes none, because it carries no line table (part 16
§16.4). The file describes the module the back end emitted, so it is written after the module lowers
and after the assembly text is built, before the assembler runs.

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
YDI 3
file "program.yev"
function "add" 5
line 0 0
line 3 2
scope 0 -
region 0 0
variable 1 0 "a" "Int64"
variable 2 0 "b" "Int64"
frame 32 16
place 1 -8 1
place 2 -16 1
place 3 -24 1
function "main" 7
line 0 0
line 1 5
line 4 6
scope 0 -
region 0 0
variable 3 0 "x" "Int64"
frame 32 16
place 1 register
place 2 -16 1
place 3 -24 1
place 5 -32 1
```

- `YDI <version>` is the first line and the only header. The version changes when the meaning of a
  line changes, and not when the compiler's version does.
- `file "<path>"` names the source the program was written in, as the compiler was given it. A path
  holding a quote, a backslash, a tab or a newline is written escaped (`\"`, `\\`, `\t`, `\n`) so it
  reads back as the path it was.
- `function "<name>" <slots>` names a function and says how many instruction slots it has, in the
  order the functions were written. The name is the source's own — `add`, where the object's symbol
  is `yev_add` — because this file describes the program a person wrote, and a reader that wants the
  symbol maps it the way the back end does.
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
  type as the source writes it, and the slot of the instruction that defines the value. A value this
  function defines no instruction for is `-` in the slot, which is a stated absence and not a guess.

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

## Where a value lives

The frame is the back end's, not the module's: `Layout::of` computes it while a function is emitted,
so the table is what the emitter hands a reader rather than something a reader recomputes. Every
function carries it:

```
frame 32 16
place 1 register
place 2 -16 1
place 3 -24 1
```

- `frame <bytes> <alignment>` is the frame the prologue reserves and the alignment it keeps, once per
  function. A frame is a whole number of its alignment, and every offset below is in words of eight
  bytes from the frame pointer.
- `place <slot> <offset> <words>` is where the value in that slot lives: its first word, counted down
  from the frame pointer, and how many words it has. A struct is one word plus its fields' words and
  an enum one plus its widest case's, so a value is not always one word.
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

## Which of YEV-IND-26's fields it carries

| Field | This cut | Where it comes from |
| --- | --- | --- |
| File names | yes | the path the compiler was given |
| Lines | yes | the line table the debug profile lowers with |
| Symbols | yes | a function's source name, which the object writes as `yev_<name>` |
| Instruction locations | yes | the slot of an instruction in its function, the frame's slot counted |
| Scopes | yes | the lowering records the scope of every instruction as it emits, because the checker's own tables are gone by the time a module exists |
| Variables | yes | the same recording: each binding's scope, name, type and the value it was bound to |
| Types | for a local | each binding carries its type's text; nothing else in the module does |
| Task information | not yet | a task is a value, and nothing records which task a frame belongs to |

The one that is still missing is missing from the module, not from the format: a `task` line is a
new line kind and a version of the form, not a change to the ones that are here. The version is 3:
version 1 had lines and names of functions, version 2 added the scopes and the names they bind, and
version 3 added the frame and the place of every value in it. Each reader refuses the versions it does
not write, so a reader of version 2 does not read a version 3 file as if it had no offsets, and a
reader of version 3 does not read a version 2 file as if it had them.

## What holds it

`compiler/tests/ydi.rs` holds it, test by test, and each test says what it holds.

`the_debug_build_writes_ydi_and_it_names_the_source_it_describes` builds five programs with the debug
profile — one with a function declared above `main`'s statements, one with no function at all, one
with comments and blank lines between its statements, one whose body holds a block of its own, and one
holding a brace inside a comment and inside a text literal — reads each file back with
`yev::ydi::parse`, and holds it to the source it was built from:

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
