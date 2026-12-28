# The standard library

The library is four modules of YEV code that the compiler carries with it:

| module | file | what it is |
| --- | --- | --- |
| `yev.core` | `compiler/library/yev/core.yev` | the generic functions every module may use |
| `yev.collections` | `compiler/library/yev/collections.yev` | lists: counting, searching, mapping, folding, sorting |
| `yev.math` | `compiler/library/yev/math.yev` | integer and float helpers |
| `yev.text` | `compiler/library/yev/text.yev` | strings: measuring, searching, splitting, joining, replacing |

They are carried by `LIBRARY` in `compiler/src/lib.rs`, one `include_str!` per module, and a project
reaches them by import: `import yev.text;` and then `text.joinWith(parts, "-")`. A project's own
module of the same name wins, so a program may write its own `yev.text` and mean it (part 20 §20.18).

## A declaration does not take a builtin's name

A function, type or case may not be named for a builtin (`YEV3043`, part 09): a compiler that picked
one of the two meanings would be choosing for the program. `text.yev` had a `join` - the function that
puts a separator between the parts of a list - and `join` is also the builtin that waits for a task.
The file could not be checked on its own at all.

It is `joinWith` now, and the name says what the second argument is: a join with something between the
parts. Renaming the *builtin* was not an option - it is part of the language, and every program that
waits for a task writes it - and keeping both names was not one either, because the rule is what keeps
a name meaning one thing.

## What compiles it

`compiler/tests/library.rs`, on every run of the suite. One test builds a project that imports all
four modules and calls a function from each, runs it, and checks the answers; the other checks each
file on its own, so a declaration that takes a builtin's name is red where it is written.

That test exists because the library had no reader: nothing in the repository imported it, so nothing
built it, and `text.yev` sat uncompilable without anything going red. A library no build reads is a
library that rots.
