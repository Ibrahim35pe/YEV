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
and before the assembler runs.

## Reading it

`yev ydi <program>` reads the file beside a program and prints what it says: the source, and each
function with its instruction count and the range of source lines its table covers. `yev ydi
<file.ydi>` reads a file directly. The command makes the same parse a debugger would, so a file it
prints is a file a reader can read, and a file it refuses is refused with the line's own reason.

## What it says

One fact per line, text, so a debugger, a profiler and a crash reader can all read it and a person
can too:

```
YDI 1
file "program.yev"
function "add" 4
line 0 0
line 2 2
function "main" 6
line 0 5
line 3 6
```

- `YDI <version>` is the first line and the only header. The version changes when the meaning of a
  line changes, and not when the compiler's version does.
- `file "<path>"` names the source the program was written in, as the compiler was given it.
- `function "<name>" <instructions>` names a symbol and says how many instruction slots it has, in the
  order the functions were written.
- `line <instruction> <source>` gives the source line an instruction was written on. It appears only
  where the line changes from the instruction before it, so a table is a list of runs and not one line
  per instruction.

A source line of `0` means the instruction has no source line: the prologue the back end writes for a
function is one, and it belongs to no line a person wrote. A reader that prints a location for such an
instruction says the program's own frame and not line 0.

## Which of YEV-IND-26's fields it carries

| Field | This cut | Where it comes from |
| --- | --- | --- |
| File names | yes | the path the compiler was given |
| Lines | yes | the line table the debug profile lowers with |
| Symbols | yes | a function's name, which is the symbol a call writes |
| Instruction locations | yes | the index of an instruction in its function |
| Scopes | not yet | the checker does not hand the lowering a scope tree |
| Variables | not yet | the same: a local's name and its slot are not in the module |
| Types | not yet | a type is named in the module, but not for a local |
| Task information | not yet | a task is a value, and nothing records which task a frame belongs to |

The four that are missing are missing from the module this is built from, not from the format: the
lines above are the whole grammar, and a `scope`, `variable`, `type` or `task` line is a new line kind
and a version of the form, not a change to the ones that are here.

## What holds it

`compiler/tests/ydi.rs` builds a program with the debug profile, reads the file back with
`yev::ydi::parse`, and holds it to the source it was built from: the file the program was written in,
each function's name, and the source lines its table names — every one of them a line of that file
that has code on it, and the first of them the line the function is declared on. A table that named a
line the source does not have, or missed the line a function starts on, fails the test.

The parse is strict on purpose: an unknown line kind, a version the reader does not write, or a `line`
before the `function` it belongs to is an error rather than something guessed at.
