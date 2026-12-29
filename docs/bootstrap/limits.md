# The two limits a run can be given more room under

Two ceilings stop a run before it ends on its own: the statement budget the interpreter counts, and
the arena a compiled program allocates from. Both are stated numbers of this toolchain rather than
properties of the language, and both are now parameters with the numbers below as their defaults.

| limit | default | where | what it stops |
| --- | --- | --- | --- |
| statements | 20,000,000 | `compiler/src/interp.rs` (`MAX_STEPS`) | `YEV4042`, the interpreter's own budget |
| arena | 8,388,608 bytes (8 MiB) | `compiler/src/native.rs` (`ARENA`) | `YEV5029`, the end of the memory a compiled program has |

## How to ask for more

    yev run <file> --max-steps 200000000
    yev build <file> --arena-bytes 268435456

Neither number changes what a program that fits in the default does: a run that asks for nothing
gets the numbers above, and `the_default_budget_is_twenty_million` and
`the_default_arena_is_eight_mebibytes` fail if either default is changed, so a change to a default is
a visible decision in a diff rather than something that happens while a parameter is being threaded.
`the_emitted_arena_is_the_constant` holds the `.space` a build writes to the size that was asked for,
read back out of the emitted text rather than trusted.

## Why they are parameters

A language whose compiler cannot compile itself because of a hard-coded number has a defect in its
design, not a program that is too big. Every toolchain lets a build be given more room; making the
number adjustable is additive, changes nothing about what the language expresses, and keeps the
runaway guard a guard - a program that never ends is still stopped, it is just stopped at a number
the caller chose.

The comment above `MAX_STEPS` already said what these are: *a ceiling on this interpreter, not a
statement about the program*. This document is the same sentence for both ceilings, with the number
written down where a reader can find it.

## What the fixed point costs

The lowering in YEV, run over its own source, is the measurement these parameters exist for. It is
recorded here when it is made, with the numbers it used: statements against the budget, bytes against
the arena, and which of the two was raised to get there.

## The two routes have different cost laws for a list

A `push` whose list is uniquely owned grows that list where it is in a compiled program, and copies
in the interpreter: the instruction carries the decision (`compiler/src/unique.rs`,
`Inst::Append`'s `in_place`), and only the back end acts on it. So the same program is linear in the
arena when compiled and quadratic when interpreted, which is a divergence and not an intention. The
interpreter's share is a named follow-on; until it lands, a measurement of what a list costs has to
say which route it was taken on.
