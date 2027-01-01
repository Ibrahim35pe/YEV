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

## The arena is addressed PC-relative, so 1.5 GiB is the ceiling

Every line the back end writes that touches the arena names it as `yev_arena+<bytes>(%rip)`. A
PC-relative reference reaches 2 GiB and no further: the displacement is 32 bits, signed, so a
reference past 2 GiB wraps and names an address two gibibytes below the one it meant.

The ceiling is the encoding's, not the linker's, and what the linker does about it depends on which
linker it is. This paragraph used to say a build asked for more than 2 GiB "does not link: the
linker stops with `relocation truncated to fit: R_X86_64_PC32 against .bss`", which was true while
`yev build` shelled out to the host `ld`. Since `f93a4f4` it links with YEV's own linker, which does
not check the displacement, so measured on this machine: `--arena-bytes 2147483648` builds silently
and the program segfaults on its first arena access, and `--arena-bytes 1610612736` links and runs.
A refused build is a build nobody ships; a segfaulting one is a build that ships, so the second is
the worse failure and the one to fix in the compiler rather than in the linker.

The linker refuses it now. A PC-relative relocation whose distance does not fit its 32-bit field
stops the build with `YEV6033`, which names the address of the reference, the distance it reaches and
the range the field has - `the reference at 0x401016 reaches 2148658646 bytes, and a PC-relative
reference reaches -2147483648 to 2147483647` at `--arena-bytes 2147483647` on this machine. So the
failure is back at build time, where the part 17 sentence says it is, and a refused build writes no
binary (`tests/arena_ceiling.rs` holds both sides: refused there, built and run at 1.5 GiB).

That check is the encoding's, not a number's: what has to fit is the distance from the instruction
that names the arena to the arena's end, so the edge moves with the program, and it moves by the
size of everything the program puts in front of the arena. For the one-statement program above, the
refused reference at `0x401016` reaches 2,148,658,646 bytes while the arena it asked for is
2,147,483,647: the difference, 1,174,999 bytes, is the text, the data and the headers that sit
between the reference and the arena's start, and that is how much of the 2 GiB this program cannot
use. A program with more in front of it loses more. 1,610,612,736 bytes builds and runs for the
walk's programs, which is why the measurement below stays inside it, and a program of one statement
builds and runs past it. No bisection for "the ceiling" is worth running,
because there is no single number to find; raising it means addressing the arena through a base
register instead, which is a change to every line that names it.

The refusal comes in two places because there are two kinds of size. A size above 2,147,483,647
cannot be encoded by any program, however small, and knowing that needs no layout at all: `yev build`
refuses the flag before it opens the source, as a usage error naming the limit and exiting 2. That is
not about speed, it is about a refusal that arrives after the whole build being the kind someone
works around. Measured on the walk (`bootstrap/lower/lower.yev`, this machine), `--arena-bytes
2147483648` took 1,701.5 ms to be refused at the link before this check and 0.9 ms after it - with
the **debug** build of the compiler, `target/debug/yev`, which is the one `tools/selfhost/gate.sh`
builds; the release build answers the same refused command in 0.8 ms, and the numbers that follow are
debug unless they say otherwise. The sizes just below the limit are the other kind: whether one fits
depends on how far the reference sits from the arena's end, only the linker knows that, and it is
the linker that refuses those, with `YEV6033`.

The near edge costs the whole build, and that is a known cost with a known cause rather than
something nobody noticed: a size under 2,147,483,647 that does not fit is refused by the linker,
which means the compile, the lowering and the emission all run first. Measured on the walk on this
machine, `--arena-bytes 2147483646` spends 1,687.1 ms before it answers `YEV6033`, and the same file
at 1,610,612,736 - which builds - spends 1,673.8 ms; with the release build the same two are 201.2 ms
and 199.7 ms. Moving that refusal earlier would mean the
compiler predicting the addresses the linker assigns, which is a different design and not a smaller
one.

## What the largest arena a program can actually run with is

Not 2 GiB. It is 2 GiB minus what the program puts in front of the arena, and the linker is what
enforces it, so the number is a property of a program rather than of the toolchain. Measured by
bisection on this machine with the release build, for the one-statement program: the largest arena
that builds **and runs** is 2,146,307,155 bytes, and the first that does not is 2,146,307,156, which
the linker refuses with `the reference at 0x401249 reaches 2147483648 bytes`. A size in that band
does not build here - it is refused, not built and then crashed.

An independent measurement of the same quantity for a different program gave 2,146,308,362 bytes as
the largest that runs, 1,207 bytes higher, which is what a program with that much less text in front
of its arena would give. Both numbers are the encoding's edge for their program; neither is a limit
of the process, and nothing here measures one, because the linker refuses the band before a binary
exists to run. What this page can say is what it measured: on this tree a size above the edge is
refused at the build, and the edge is per program.

## One number in three places, and what holds them together

The width is 32 bits, and it is written three times. `native::MAX_ARENA` states it. `main.rs`
compares the flag against it and refuses a size above it before the source is read. The linker reads
neither: it computes the distance from the reference to the field and refuses what does not fit
(`YEV6033`), and it is the only one of the three that knows the truth for a given program, because
that truth is a distance rather than a size.

What drifts first is the constant against the linker. They agree today only because a distance is
the size plus whatever sits in front of the arena; if the field ever widened, `MAX_ARENA` would be
the line still refusing sizes the linker would accept, and nothing would fail - a limit narrower
than the machine's is invisible to a test that passes on both sides of it. The flag check is the
cheapest of the three to keep true, because it states the same number as the constant in the same
sentence a reader checks.

Deriving it in one place means the emitter writing the field's width into what it produces and the
linker refusing from what it reads, with `MAX_ARENA` computed from that width instead of stated. That
is a change to the object format as well as to two files, and it is not worth doing while the width
is the ABI's and the ABI does not move.

A binary built before this check existed is not affected by it: nothing re-checks a program already
linked, and one built at a size past the field still dies on its first arena access. It has to be
rebuilt, and the rebuild refuses it.

What the lowering in YEV needs to run over its own tree, measured with that ceiling in reach and
with the copying path reserving twice the length or four entries, whichever is more: 872,415,232
bytes (832 MiB) stops with `YEV5029`; 939,524,096 bytes (896 MiB) runs to the end of the walk and
prints its refusal (`uncovered fn walk_expr`). The need is therefore between those two.

## What the walk needs today

Measured on the tree of commit `fb44f6f`, the last commit before this paragraph that changes code,
by bisection over `--arena-bytes` with `YEV5029` as the probe: 805,306,368 bytes (768 MiB) stops the
walk with `YEV5029`, and 806,354,944 bytes (769 MiB) runs it to the end, lowering its own source to
`identical 62 of 62` with 0 diff lines from `tools/selfhost/gate.sh`. The need is therefore between
those two numbers, and the default arena of 8,388,608 bytes is about ninety-six times too small for
it. Each step of the bisection is a real build at that size and a real run - the harness's own, with
its window at the whole file - so the number is the smallest `.space` at which the walk finishes,
not a report from inside the runtime, and no surface was added to measure it. The paragraphs above
are the earlier measurement, kept as the record of it: that walk stopped at `uncovered fn walk_expr`
and needed between 832 and 896 MiB, and the walk that finishes needs less.

Three settings of that floor, measured on the same tree: with no floor (twice the length only) the
walk copied 15,427,892 times and needed between 1,152 and 1,280 MiB; with a floor of two it did not
finish at 896 MiB; with a floor of four it copied 6,657,563 times and finished at 896 MiB; with a
floor of eight it copied 6,302,267 times and needed more than 1,024 MiB. Four is the smallest need
measured, and the reason a bigger floor is worse is that a floor is room every small list pays for,
and the lowering builds a great many small lists.

## The arm's heap is this target's, and it is a hundred and twenty-eight times smaller

The x86-64 back end allocates from `ARENA` in `compiler/src/native.rs`: eight mebibytes, and
`--arena-bytes` moves it. The arm's heap is `HEAP_BYTES` in `compiler/src/native_arm64.rs`, and it
is `READ_LIMIT` plus thirty-two kilobytes - 65,536 bytes, 128 times smaller - with no flag that
moves it. This is a limit of the target rather than of the language, and it is the one that decides
which programs a phone can run that a desktop can.

The reason is how this back end names memory: `adr` reaches one mebibyte from the instruction, the
region has to be addressable from `.text`, and this assembler has no `adrp`. A mebibyte of read
scratch and a mebibyte of heap put the region past that reach and the linker refuses the program
(`YEV6033`, measured: the `adr` reached 2,170,589 bytes). Lifting it is `adrp` and the low-twelve
relocation, which is Q-23 in `docs/spec/OPEN-QUESTIONS.md`. Whether to lift it is the specification
owner's decision, not this document's.

What it means for a program: one the interpreter and x86-64 run can stop on the arm with `the heap
is full` (`YEV5029`), and where it stops is pinned rather than left to be discovered -
`a_text_built_in_a_loop_stops_where_this_targets_heap_ends` in `compiler/tests/aarch64_program.rs`
builds a text a piece at a time and measures that 246 turns run and 247 stop, on tree `86d98bd8`,
while the same program at 250 turns prints 500 bytes on x86-64.
