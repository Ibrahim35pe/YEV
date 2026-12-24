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

## Timeline

Bootstrap is Phase 5 in [../ROADMAP.md](../ROADMAP.md). Nothing in Phase 0 tries to
anticipate it beyond keeping the pipeline clean: the phases of compilation are
separate modules with plain data between them, so each one can be rewritten in
YEV on its own, and the language's own features can replace them one at a time.
