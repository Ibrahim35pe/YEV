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
function with its instruction count and the range of source lines its table covers. `yev ydi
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
YDI 1
file "program.yev"
function "add" 5
line 0 0
line 3 2
function "main" 7
line 0 0
line 1 5
line 4 6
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

An instruction with no source line after one that has a line is not a case this format describes.
Only the frame and a function's parameter copies have no line, and both come before the body, so a
lineless instruction later in a function is a defect in the lowering and not a choice the writer can
make: the writer refuses the file and names the function and the slot, and `yev build` reports it
instead of writing a file no reader could read. The reader refuses such a table too. A writer that
gave the instruction the line before it would say it belongs to a line nobody wrote, which is the
same defect this file refuses for the frame.

## Which of YEV-IND-26's fields it carries

| Field | This cut | Where it comes from |
| --- | --- | --- |
| File names | yes | the path the compiler was given |
| Lines | yes | the line table the debug profile lowers with |
| Symbols | yes | a function's source name, which the object writes as `yev_<name>` |
| Instruction locations | yes | the slot of an instruction in its function, the frame's slot counted |
| Scopes | not yet in this file; the module carries them | the lowering records the scope of every instruction as it emits, because the checker's own tables are gone by the time a module exists |
| Variables | not yet in this file; the module carries them | the same recording: each binding's scope, name, type and value |
| Types | not yet | a type is named in the module, but not for a local |
| Task information | not yet | a task is a value, and nothing records which task a frame belongs to |

The four that are missing are missing from this file, not from the format: the lines above are the
whole grammar, and a `scope`, `variable`, `type` or `task` line is a new line kind and a version of
the form, not a change to the ones that are here. Scopes and variables are already in the module:
`yir::Function` carries the scope tree, the names each scope binds, and the scope of every
instruction, and `compiler/tests/lowering.rs` holds a shadowed name to it — so the next increment is
the two line kinds and the version, not the recording.

## What holds it

`compiler/tests/ydi.rs` builds three programs with the debug profile — one with a function declared
above `main`'s statements, one with no function at all, and one with comments and blank lines between
its statements — reads each file back with `yev::ydi::parse`, and holds it to the source it was built
from:

- every function's table opens with slot 0 at line 0, and no other entry is at line 0, so a writer
  that attributed the frame to the line the function opens on fails;
- every function the source declares is named, and its non-zero entries are exactly the lines of its
  own body, so a table shifted by one line fails;
- `main`, which the source does not declare, is named, and its non-zero entries are exactly the lines
  of the file's own statements — the check that a table naming a line nobody wrote cannot pass;
- slots rise, and no slot is past the count the `function` line gave;
- the writer refuses a module whose function has a lineless instruction after one that has a line,
  and the refusal names the function and the slot. That one is held by a test that builds the module
  and hands it to the writer, not by a hand-written file, because the writer is what has to hold it.

A table that named a line the source does not have, put the frame on a line, or missed the line a
function starts on, fails the test.

The parse is strict on purpose: an unknown line kind, a version the reader does not write, a `line`
before the `function` it belongs to, or a table that does not open with the frame's slot at line 0 is
an error rather than something guessed at.
