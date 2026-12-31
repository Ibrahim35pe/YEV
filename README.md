# YEV

**YEV is a programming language of its own.** Its grammar, compiler, core, type
system, standard library, package manager, developer tools and application
engines are designed for YEV, not borrowed from another language.

[العربية](README.ar.md)

---

## Status

Phases 0 to 12 and phase 14 are done and phase 13B is closed; phase 13 is partly built, and phase 15 is in progress with its acceptance
unmet. The one place that says where each phase stands is [`ROADMAP.md`](ROADMAP.md), with the
specification parts each implements and the tests that prove it. Why the first compiler is written
in Rust rather than in YEV is a build step and not a definition of the language: that argument is in
[`docs/bootstrap.md`](docs/bootstrap.md).

### What each phase delivered

- phases 0 to 7 are done;
- phase 8, the standard library core, was accepted at `73f0e98`;
- phase 9, concurrency, was accepted at `9aa2fdd`;
- phase 9B, the resumable interpreter and the waits built on it, is finished at
  `564bca8`: frames, `async`, loops that keep their position, `sleep`, channels,
  actors, streams and `with_timeout`;
- phase 10, metaprogramming and reflection, is finished: attributes with their
  closed registry, `@derive(Eq)`, `@reflect` with `yev metadata`, and macros;
- phase 11, YIR and the first native back end, is finished: a program compiles
  to an x86-64 executable that answers what the interpreter answers, over the
  subset `docs/spec/16-compiler-and-ir.md` §16.5 lists, with four optimisation
  passes, `debug` and `release` profiles, an object file a test links by hand with the
  host's `ld`, which with the host's `as` is the stopgap part 31 §31.3–§31.6 replace, a
  line table in a debug build, unwind information for every function, and a
  register allocator that keeps one register's worth of constants out of their
  slots. The allocator's next increment is more registers, the callee-saved ones,
  and a path that does not reserve a slot for a value it keeps in a register; the
  three profiles that are not built stay refused by name;
- phase 12, the assembler, the object file and the linker, is done: YMA's text, its parser and its
  length table over the distinct instruction lines the back end emits, an ELF64 relocatable object
  with `.eh_frame` that the host's `ld` links, and YEV's own linker, which reads an object, resolves
  names across objects and places the sections by permission. What the close names as not in it: the
  ABI document and the disassembler. `yev build` no longer shells out to the host's `as` and then
  `ld`: since `f93a4f4` it writes the object with `elf::object_keeping_locals` and links with
  `linker::link`, and runs no host tool;
- phase 13, the reproducible bootstrap, is partly built: the subset the compiler source may use and
  the lexer, the parser, the resolver and the checker written in YEV are in `bootstrap/`, each
  answering what Stage 0 answers over the corpus, and the checker in YEV answers sixteen of the
  twenty-two codes over the forty-three cases `compiler/tests/bootstrap_checker.rs` names; the fixed
  point and the clean rebuild are not, and the lowering and the back end in YEV are built - the walk
  lowering the compiler's own source writes the same lines `yev lower` writes, 62 of 62, 0 diff
  lines;
- phase 13B, the Unicode tables the bootstrap lexer needs, is closed at `aa2dcf3` / tree `b408261d`;
- phase 14, the debugger and the developer tools, is done: a debug build writes YDI and `yev ydi`
  reads it, carrying the line of every instruction, the scopes and the names they bind, where a
  value lives, and where each slot's bytes begin; the formatter, the debugger, the profiler and the
  test runner are built and held by the tests its row in [`ROADMAP.md`](ROADMAP.md) names;
- each phase's record is in [`docs/reviews/`](docs/reviews/) where one has been written — phase
  11's is [`phase-11.md`](docs/reviews/phase-11.md), which says what the phase built, what moved out
  of it and what its acceptance rests on, and does not give a verdict, because that is the
  reviewer's — and the evidence file beside it lists, row by row, the requirement, the exact command
  that checks it and what the command printed.

[`ROADMAP.md`](ROADMAP.md) names, for every phase, the specification parts it
implements and the state it is in, and its table is the one place that says where
the build actually is. What the compiler does today, exactly, is stated in
[SPEC.md](SPEC.md).

This project is MIT licensed: see [LICENSE](LICENSE).

## Quick start

Requirements: a Rust toolchain (`rustup` installs one from <https://rustup.rs>).

```bash
git clone https://github.com/Ibrahim35pe/YEV
cd YEV
cargo build --release

./target/release/yev run examples/hello.yev     # run a program
./target/release/yev check examples/primes.yev  # check it without running it
./target/release/yev --version
```

```console
$ ./target/release/yev run examples/hello.yev
Hello, YEV!
```

## The language at a glance

```yev
// Functions, parameters, return values, and recursion.
fn fib(n) {
    if (n < 2) {
        return n;
    }
    return fib(n - 1) + fib(n - 2);
}

var i = 0;
while (i < 10) {
    print(fib(i));
    i = i + 1;
}
```

## What works today

The table says what the compiler does now, not what the first phase did. The
roadmap's table says which phase each of these came from.

| Area | Built |
| --- | --- |
| Values | `Int8` to `Int128`, `UInt8` to `UInt128`, `Float16`, `Float32` and `Float64`, `Bool`, `String`, `Unit`, `Option`, `Result`, `List`, `Set`, `Map`, `Array`, tuples, structs, enums |
| Types | static types with inference inside a body, generics with `where` clauses, traits and their implementations, function types, `Self` |
| Objects | `struct` and `enum` declarations, pattern matching with guards, `extension` methods, `trait` implementations |
| Functions | declarations, parameters, `return`, recursion, overloading, closures that capture, `defer`, the `inline`, `noinline` and `tailrec` hints |
| Control flow | `if` / `else if` / `else`, `while`, `loop`, `for` over anything that has `items`, `match`, blocks |
| Errors and contracts | `panic`, `assert`, `requires` and `ensures`, `Result` with `?`, `defer` |
| Ownership | `File` as a handle with one owner, borrows that live for the call, a moved name refused until it is bound again |
| Modules and projects | `yev.toml`, `import`, a project built module by module with `yev run <dir>` |
| Standard library | `yev.collections`, `yev.math` and `yev.text` |
| Concurrency | tasks with `spawn`, `join`, `cancel` and `await`, `TaskGroup`, `Channel<T>` with `send` and `receive`, actors, `Stream<T>` with `next`, `sleep`, `with_timeout`, and an `async` property that travels with the value |
| Metaprogramming | `@deprecated("...")` as a rule the checker enforces, and `@derive(Eq)`, whose generated method `yev derive <file>` prints |
| Checks before running | resolution and types, every rule the specification states for the subset, one diagnostic at a time with file, line, column and a caret |
| CLI | `yev run`, `yev check`, `yev derive`, `--version`, `--help` |

## What is not implemented yet

These are honest gaps, not hidden ones. Every one of them is a later phase in
[ROADMAP.md](ROADMAP.md), and several depend on decisions the specification has
not made yet:

- no native code generation: programs are interpreted, and there is no artefact
  to measure
- reflection and macros: the rest of phase 10
- packages, a lock file and a registry
- a formatter, a debugger and editor integration
- serialisation and the derivations that would generate it
- `throws` and `try` / `catch`, which wait on an open specification question
- only the first error in a program is reported
- call depth is bounded, and the interpreter reports an error instead of
  overflowing the host stack

## Repository layout

| Path | What lives there |
| --- | --- |
| `compiler/` | The bootstrap compiler: a Rust crate with the lexer, parser, AST, resolver, interpreter and the `yev` binary. |
| `docs/` | The grammar, the architecture, and the bootstrap plan. |
| `examples/` | YEV programs that exercise the language, each with its expected output in `examples/expected/`. |
| `tests/` | Test fixtures and the end-to-end tests for the command line interface. |
| `tools/` | Shell scripts for the checks a contributor runs locally, the same ones CI runs. |
| `.github/workflows/` | Continuous integration: format, lint, build, test. |
| `docs/spec/` | The normative specification: one file per part, an index, the open questions, and the two source documents in `source/`. |
| `SPEC.md` | The language's principles, the subset the bootstrap compiler implements and the decisions still open. |
| `ROADMAP.md` | The phases from this foundation to a self-hosted language with a native backend. |

## Building and testing

```bash
cargo build            # build the compiler
cargo test             # run the test suite
bash tools/check.sh     # everything CI runs: format, lint, build, test
bash tools/run-examples.sh  # run every example and compare it with its expected output
```

The test suite covers the lexer, the parser, the resolver, the interpreter and
the command line interface, and it runs every program in `examples/` against the
output recorded in `examples/expected/`. An example without an expected output
file fails the suite, so the documentation cannot drift away from the compiler.

## Documentation

- [SPEC.md](SPEC.md): what YEV is, what the bootstrap compiler implements, and what is still open.
- [ROADMAP.md](ROADMAP.md): the phases of the language, from foundation to native backend.
- [docs/grammar.md](docs/grammar.md): the lexical rules and the grammar in EBNF.
- [docs/architecture.md](docs/architecture.md): how the compiler is put together.
- [docs/bootstrap.md](docs/bootstrap.md): how the compiler becomes a YEV program.
