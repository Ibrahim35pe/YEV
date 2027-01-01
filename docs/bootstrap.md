# Bootstrapping YEV

A language that can only be compiled by a compiler written in another language is
not finished. YEV's goal is a compiler that is a YEV program, and a language whose
implementation no longer depends on anything but itself.

This document describes how that happens, and what it does and does not mean.

## What bootstrap does not mean

The first compiler is written in Rust. That is a build step, not a definition of
the language:

- the Rust compiler is not part of the language's semantics: it adds no types, no
  syntax, and no escape hatch into Rust's runtime;
- a YEV program never contains Rust, and never links against Rust code by hand;
- when the YEV compiler exists, the Rust compiler becomes a tool used once to
  produce it, and the language's development continues without it.

The rule that makes this real is the one in `SPEC.md` section 2: **anything a
program needs that the language does not have becomes a YEV library or a YEV
engine, never a dependency on another language's ecosystem.**

## The stages

| Stage | Compiler | Written in | Compiles | Purpose |
| --- | --- | --- | --- | --- |
| 0 | bootstrap compiler (this repository) | Rust | YEV | Define the language and run its first programs. |
| 1 | YEV compiler | YEV | YEV | Rewrite the compiler in the language it compiles. |
| 2 | YEV compiler, self-hosted | YEV | YEV, including itself | Prove the language can carry its own implementation. |

### Stage 0: the bootstrap compiler

Today. The compiler in `compiler/` is the reference implementation of the Phase 0
subset. Its job is to be correct and readable, and to fix the language's behaviour
in tests, so that the YEV version can be checked against it line by line.

### Stage 1: the compiler in YEV

The port goes in the same order as the pipeline: lexer, parser, resolver,
interpreter, command line. Each part lands with the tests that already exist for
its Rust counterpart, and the two compilers are run side by side on the whole
test suite and every example.

A YEV compiler at stage 1 is compiled by the Rust compiler. That is the last time
another language is needed.

### Stage 2: self-hosting

The YEV compiler compiles itself. The test of a real bootstrap is a **fixed
point**: compiling the compiler's source with itself produces a compiler that
compiles the same source to the same result. The suite then runs against the
compiler built by itself, not the one built by Rust.

## What stage 1 needs from the language

Self-hosting is the strongest pressure a language can be put under, and it sets
the minimum for the specification. The compiler needs:

- text handling that is efficient enough to read and write source files, and to
  build strings without copying them repeatedly;
- data structures: lists, maps, and records at the very least;
- sum types or an equivalent for the syntax tree, and pattern matching to walk it;
- error handling that does not lose the position of a failure;
- a way to read files, write to standard output and standard error, and set an
  exit code;
- modules, so the compiler is more than one file;
- the package manager, so the compiler's dependencies are declared in YEV.

Those requirements are why the roadmap puts data and types (Phase 2), modules and
packages (Phase 3), and the standard library (Phase 4) before self-hosting
(Phase 5). Writing the compiler in YEV before those exist would mean writing the
language's most demanding program in a language that cannot express it.

## How the port is kept honest

- **One suite, two compilers.** Every test in the repository runs against both
  compilers during stage 1, and the results must match exactly, including
  diagnostics and exit codes.
- **The examples are the contract.** `examples/` with `examples/expected/` is the
  behaviour the two compilers must agree on.
- **No quiet divergence.** When the YEV compiler and the Rust compiler disagree,
  the specification decides which is right, and both are fixed to match it. A
  difference is never resolved by changing the test.
- **The fixed point is a test.** Stage 2 is done when the compiler built by itself
  builds itself again to the same result, and that check runs in CI.
- **A form is read as bytes.** Every form this bootstrap compares - tokens, trees,
  scopes, types, diagnostics - measures a span in byte offsets, and a reader that
  opens the source as text normalises line endings and shifts every offset after the
  first line by one. That is not a hypothesis: a measurement of the type table
  produced expressions starting mid-identifier (`um + n` for `sum + n`) until the
  sources were read with `read_bytes`. Anything that compares a span reads bytes.

## What one case costs

Measured on the queue that built the AArch64 back end, over the three patches in it
that added a conformance case: the patch that added one case moved 30 files, the one
that added two moved 28, and the one that added three moved 29. The cost is not per
case - it is a fixed set of about thirty places that a change in the corpus's size
touches, every time:

- eleven `const CASES` in `compiler/tests/` (ast, check, checker, lower, parser, resolve,
  resolver, tokens, types_table, lower_form, and the corpus's own count);
- the counts each of those records pins: the resolver's answered, scopes, bindings,
  uses and items; the checker's accepted and its walk; the parser's covered; the
  lexer's covered list, by name; the lowering's claimed list and its count;
- `compiler/tests/native-floor.txt`, `compiler/tests/optimisation-floor.txt` and the
  native snapshot, each regenerated by a blessed run;
- `round_trip`'s emitted count, `doc`'s documented pages, `format`'s file, comment and
  comment-line counts, `lower_form`'s instruction count;
- the prose that states them: `ROADMAP.md`'s phase cells and the claim lists that hold
  them in `compiler/tests/roadmap.rs`, `docs/ydi.md`, and the numbers in
  `docs/bootstrap/{parser,check,resolve,tokens}.md`.

Nothing here is a proposal to change; it is what adding a case costs today, written
down so the next person budgets for it rather than discovering it. Deriving those
counts in one place would mean a single module that answers each number from the
corpus and the records - the tests and the prose both reading it, and the two floors
and the snapshot regenerated by one blessed command instead of three - and it is a
change of its own, not a step in any row.

## Where the walk's arena ends, measured

The self-host gate builds the YEV lowering and runs it over its own source, and the
arena it is given is a hard stop: a run that uses it up is refused with `YEV5029`. The
numbers below are the nearest failing and passing values, in bytes, by bisection with
the gate's own harness over windows of `bootstrap/lower/lower.yev`, measured on
`1357e7a`:

| lowered functions | nearest failing | nearest passing |
| --- | --- | --- |
| 9 | 8,619,183 | 8,619,184 |
| 33 | 335,544,320 | 402,653,184 |
| 62 (the whole file) | 796,917,760 | 801,112,064 |

The cost is not a function of how many functions a window holds. Nine functions need
about 8 MiB, thirty-three need between 320 and 384 MiB, and the whole file needs about
764 MiB: three and a half times the functions costs forty-six times the arena, and
then under twice the functions costs twice again. What dominates is which functions
the window includes, not how many - so a smaller source is not reliably a cheaper one,
and a number quoted as "about N MiB for M functions" is not a number this harness can
support. The three pairs above are what it can.

## What the harness guarantees about host state

A case in `tests/conformance/cases/` that works with a file names the path in its
source, and a test that runs cases runs each one twice: once interpreted, once
compiled and linked. The two answers are compared, and the interpreter's is the
reference. That comparison means something only when both runs start from the same
filesystem and neither is disturbed while it runs, so the harness holds two
guarantees and both are load-bearing:

- **The same starting state.** Before each of the two runs, the harness removes
  every absolute path the case names, so a run begins with none of them present.
  A leftover file from an earlier run, from another case, or from anything else on
  the host is not part of the program's answer.
- **One case at a time.** The tests of a binary that run programs hold one lock for
  the whole of the test, so two cases cannot hold the same host path at once. The
  cases were written before the harness had this, and a case that writes a fixed
  path makes the answer depend on who else is running otherwise: `create` truncates,
  so a read can see what another run left a moment ago, and the same tree then
  answers differently under a different thread count or on a slower machine.

A disagreement prints the state the case's files held after each run, so a failure
carries the evidence rather than only the two answers. A new case that writes a file
inherits both guarantees and needs to do nothing; a harness that stops providing them
turns every case that touches a file into one whose answer depends on the machine.

## Timeline

Bootstrap is Phase 5 in [../ROADMAP.md](../ROADMAP.md). Nothing in Phase 0 tries to
anticipate it beyond keeping the pipeline clean: the phases of compilation are
separate modules with plain data between them, so each one can be rewritten in
YEV on its own, and the language's own features can replace them one at a time.
