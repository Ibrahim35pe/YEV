# The subset of YEV the compiler source may use

Part 31 §31.8 makes Stage 1 "the compiler's core parts written in YEV, within a stable language
subset", and Stage 2 "Stage 1 building itself". The subset is the load-bearing decision of the phase:
a compiler written in a language that is still moving cannot be the fixed point of a bootstrap, and
a compiler that uses a construct the back end cannot compile cannot be built by Stage 0 at all.

The subset is the intersection of two sets, and the second is the tighter one. The checker accepts
more than the back end lowers: a program can pass every check and still stop at lowering with
`YEV5016`, which is what happened to the first draft of the probe, written with `Array<T, N>`, a map
and its `get`, `!= none` and a named argument. The compiler source has to become a binary, so a
construct that is checked and not lowered is not usable, however much of the specification defines
it. What the back end reaches today is therefore the boundary, and the boundary moves only when the
lowering moves.

This file states the subset, what the source may not use, and how the subset is held. It is checked
by `compiler/tests/bootstrap_subset.rs`, which compiles, lowers and runs one probe program that uses
every permitted construct, and refuses a program for each excluded word that the toolchain refuses
today.

## What the source may use

Each row is a construct the probe program uses, the spec part that defines it, and the line of the
probe that holds it. The table is the whole subset: a construct not in it is not in the subset, even
when the compiler accepts it, and adding one means adding it to the probe first.

| Construct | Defined in | Held by |
| --- | --- | --- |
| `Int64`, `Bool`, `String` and their literals | [07](../spec/07-types-and-values.md) | `total`, `flag`, `"word"` |
| a struct, built and its fields read | [09](../spec/09-object-model.md) §9.1 | `Pair(1, 2)`, `pair.left` |
| an enum whose case carries a named field, the case built | [09](../spec/09-object-model.md) §9.1 | `Number(value: Int64)`, `Number(3)` |
| `match` over an enum's cases, binding a case's field | [07](../spec/07-types-and-values.md) §7.5, [10](../spec/10-control-flow-and-patterns.md) | `describe` |
| functions, parameters, returns, recursion | [08](../spec/08-functions-and-expressions.md) | `count_down` |
| `let`/`var` and assignment | [06](../spec/06-lexical-structure.md) §6.3 | `var total: Int64` |
| `if`/`else` | [10](../spec/10-control-flow-and-patterns.md) §10.1 | `if (n <= 0)` |
| `while` with `break` and `continue` | [10](../spec/10-control-flow-and-patterns.md) | `positive` |
| `loop` with `break` and `continue` | [10](../spec/10-control-flow-and-patterns.md) | `run` |
| `guard` | [10](../spec/10-control-flow-and-patterns.md) §10.1 | `answer_or` |
| `defer` whose block does not leave the scope | [10](../spec/10-control-flow-and-patterns.md) §10.1 | `with_defer` |
| a bare block | [10](../spec/10-control-flow-and-patterns.md) | the `inner` block in `run` |
| a list built from its values, its length, a position read, a value pushed | [07](../spec/07-types-and-values.md), [20](../spec/20-standard-library.md) §20.3 | `doubled` |
| `for` over a list, and `for` over a `range` in the loop head | [10](../spec/10-control-flow-and-patterns.md) §10.3 | `for (value in values)`, `for (step in range(0, 3))` |
| `some`, `none`, `??` | [07](../spec/07-types-and-values.md) §7.6 | `answer_or` |
| arithmetic, comparison, `&&`, `!` | [08](../spec/08-functions-and-expressions.md) | `flag` |
| `print` | [20](../spec/20-standard-library.md) | `run` |
| `text_length`, `text_byte` and `text_slice` on a `String` | [20](../spec/20-standard-library.md) §20.2 | `text_length(word)`, `text_byte(word, 1)`, `text_slice(word, 0, 2)` |
| `read_bytes` on a path, answering its bytes or `none` | [20](../spec/20-standard-library.md) §20.5 | `read_bytes("/yev/probe/absent")` |
| two texts compared with `==` and `!=` | [20](../spec/20-standard-library.md) §20.2 | `text_slice(word, 0, 3) == "yev"` |
| `int_text` on an `Int64`, answering its decimal digits | [09](../spec/09-object-model.md), [20](../spec/20-standard-library.md) §20.2 | `int_text(total)` |
| `Float64` and its arithmetic | [07](../spec/07-types-and-values.md) | lowered, and the compiler source uses it nowhere: the lexer's number parsing is integer work |

`Float64` is the one row the probe does not use. It is in the subset because the lowering reaches it
and the lexer's work does not need it; the row says so rather than leaving the reader to wonder why
the probe is one construct short of the table.

## What the compiler accepts and the back end cannot lower yet

These pass the checker and stop at lowering with `YEV5016`, so the source may not use them. Each one
was watched stopping there while the probe was being written:

- `Array<T, N>`, a fixed-length array: a binding of one is not lowered.
- `Map<K, V>`, its bracket literal and `get`: a binding of one is not lowered, and `get` is not
  reached.
- `!= none`: the lowering knows `some`, a `none` whose type the place gives it, and `??` on an
  optional, and it does not compare an optional against `none`. A `guard` settles a condition, not
  an optional, so the source tests an optional with `??`.
- a named argument, `Pair(left: 1, right: 2)`: a struct and a case are built by position. The
  field's name is part of the declaration and not of the construction (part 07 §7.5).
- `+` on two texts the compiler cannot fold, which is any join whose operand is computed at run
  time: `YEV5028`, "adding two texts is not compiled to machine code yet". A join of two texts the
  compiler knows at build time is folded and does reach the back end, which is why the probe cannot
  hold this one - it has to be a join whose operands come from a call the compiler cannot see
  through, or the row passes without the back end having done anything. `YEV-STD-03` in part 20
  §20.2 states what a join answers; the back end does not answer it yet, and the lexer in YEV needs
  it before it can write a line.

The list is not a plan. A construct leaves it when the lowering reaches it, and it joins the subset
by joining the probe in the same patch that makes the probe pass.

## A symbol table is a list of pairs

The source builds no map. Its symbol table is a `List` of `struct Binding { name: String, kind: Int64 }`,
appended with `push`, and a lookup walks it from index 0 and answers the first entry whose name is the
key. A name declared twice is appended again and the lookup takes the last match, which is what a
scan from the front with no in-place replacement can offer, and which is also what the language says
a redefinition means.

The reason is the fixed point. A map would put the map, its bracket literal, `get` and the lowering
of all three between the source and the binary that builds it, and the fixed point should depend on
the least language we can get away with.

**What the scan costs.** A lookup over a table of n names compares n times at worst and n/2 times on
average, and there is nothing in the language that makes it cheaper. Measured: 7,500 scans of a
750-name table answer in 8 ms, on the machine that ran the suite (Intel Xeon 6975P-C, one vCPU, debug
build of the compiler, `--release` not used). That is about 1 µs a scan of 750 names, or about 3 ns a
comparison.

**What building the table costs, and the ceiling it puts on the source.** A collection is a value
(part 07 §7.2, YEV-TYPE-23): `push` answers a new list, the old one stays in the arena, and nothing is
ever freed. Building a table of n entries therefore costs n²/2 × the entry's bytes in an arena of
8 MiB, and the ceiling arrives quickly. Measured on the same machine, through the same path a reader
runs:

| Shape | Builds and runs | Refused with `YEV5029` |
| --- | --- | --- |
| a table of pairs, 16 bytes an entry | 750 entries | 1,000 entries |
| a list of `Int64`, 8 bytes an entry | 1,000 entries | 1,500 entries |

Both columns agree with n²/2 × the entry's size against 8 MiB: 1,000 pairs is 8.0 MB and 1,500
`Int64`s is 9.0 MB. `bootstrap/cost/lookup.yev` is the probe, and `compiler/tests/bootstrap_cost.rs`
holds both numbers - the sum a 750-name table answers, and the size at which a 1,000-name one stops
while it is being built.

**What it means for the source.** A table grown one `push` at a time holds about a thousand entries
and no more, so the compiler's tables are per-scope and small, and it keeps no table of every name in
a program. This is a constraint of the back end and not of the language: an in-place `push` when the
list is uniquely owned would make building a list cost n × the entry's size instead of n²/2 ×, and it
would lift the ceiling without adding a feature the source has to learn. It is not taken here, because
it is a change to the back end and this phase's list does not contain it. If the source cannot be
written in a shape an ordinary YEV program would take, that is the moment to revisit it, and the
record will say so rather than the source quietly bending around it.

## What the toolchain refuses today

These are words the lexer reserves and the compiler refuses, so a source that used one would not
compile at all. The list is the reserved words that name a feature the specification defines and no
phase has built:

`throws`, `try`, `catch`, `finally`, `throw` (part 12 §12.8: the error model's transfer is not built),
`class`, `interface`, `union`, `alias`, `extends`, `implements`, `operator`, `init` (part 09's object
model beyond structs and enums), `yield` (generators), `select`, `isolate` (part 13 beyond tasks,
channels and streams), `unsafe`, and the interface framework's words from part 19. That is 17 words,
and the second test writes a program for each and refuses to accept any of them.

## Built but excluded by policy

These are constructs the back end does reach and the compiler source does not use, because the
bootstrap's fixed point should depend on as little of the language as it can:

- concurrency: `task`, `await`, `async`, `Channel`, `Stream`, `actor`, `with_timeout` (part 13). A
  compiler is a function from source text to bytes; the bootstrap has no use for a task, and a fixed
  point that scheduled work would be a fixed point that depended on a scheduler.
- function values and closures (part 08, part 11). The compiler's dispatch is `match` over an enum.
- the standard library beyond text and lists (part 20). The compiler reads bytes, builds trees and
  writes bytes; `yev.math` and `yev.collections` are not on that path.

## Why the subset is stated before the source

The order matters: a subset written after the source is a description of what was written, and a
description of what was written cannot refuse anything. Written first, it is a rule the source is
held to, and two of its three claims can fail today: the 17 refused words are refused by this
compiler now, and the probe program is built by `yev build` and run as the binary that command
writes, with its output read - the arithmetic comes to 40, the `defer` block ran, the flag held,
and the joined text is the two texts one after the other. The run is the binary's and not the
interpreter's on purpose: a row's claim is that the back end reaches the construct, and assembly
that is merely not empty cannot hold it.

The third claim arrives with the source: when `bootstrap/` holds YEV, a test reads it and refuses any
excluded word, and refuses any construct the probe program did not exercise. That test cannot exist
before there is a source to read, and saying so here is the difference between a rule that is
waiting for its subject and a rule that was never written.
