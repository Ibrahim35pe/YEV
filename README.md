# YEV

**YEV is a programming language of its own.** Its grammar, compiler, core, type
system, standard library, package manager, developer tools and application
engines are designed for YEV, not borrowed from another language.

[العربية](README.ar.md)

---

## Status: phases 0 to 8 are built, phase 9 is in progress

The compiler really runs programs, and each phase that is finished says so in the
roadmap with the specification parts it implements and the tests that prove it:

- phases 0 to 7 are done, and phase 8, the standard library core, was accepted at
  `73f0e98`;
- phase 9, concurrency, is in progress: a task queue with `spawn`, `join`,
  `cancel` and statement-level `await` is built, and `Sendable`, task results and
  the rest of part 13 are not;
- the verdict for each phase is in [`docs/reviews/`](docs/reviews/), and the
  evidence file beside it lists, row by row, the requirement, the exact command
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
    print(fib(i));      // the one builtin in Phase 0
    i = i + 1;
}
```

## What works today

| Area | Phase 0 |
| --- | --- |
| Values | `int` (64-bit), `float` (64-bit), `string`, `bool`, `null` |
| Variables | `let` (bound once), `var` (assignable), `const` (bound to a literal), block scoping, shadowing |
| Operators | `+ - * / %`, `== != < <= > >=`, `&& || !`, with the usual precedence |
| Control flow | `if` / `else if` / `else`, `while`, blocks |
| Functions | declarations, parameters, `return`, recursion, calls before declaration |
| Builtins | `print` (any number of arguments, space-separated, newline at the end) |
| Comments | `// line`, `/* block */`, `///` and `/** */` documentation comments |
| Strings | UTF-8, one line or `"""` multi-line, with `\n \t \r \0 \\ \"` escapes |
| Numbers | decimal, `0b`, `0o` and `0x` integers, `_` between digits, floats, `#Type` suffixes |
| Identifiers | any Unicode letter, so YEV programs may name things in any language |
| Checks before running | undefined variables, unknown functions, wrong argument counts, duplicate declarations, `return` outside a function, assignment to a `let` |
| Errors | one diagnostic per run, with the file, line, column, source line and a caret |
| CLI | `yev run`, `yev check`, `--version`, `--help` |

## What is not implemented yet

These are honest gaps, not hidden ones. Every one of them is a later phase in
[ROADMAP.md](ROADMAP.md), and several depend on decisions the specification has
not made yet:

- no static type system: values carry their type at runtime
- no arrays, lists, maps, structs, or any other data structure
- no modules or namespaces: a program is a single file
- no function values, closures, or higher-order functions
- no error handling constructs (`try`, result values, panics)
- no standard library beyond `print`
- no package manager, formatter, debugger, or editor integration
- no native code generation: programs are interpreted
- call depth is limited to 200 frames, after which the interpreter reports an
  error instead of overflowing the host stack
- only the first error in a program is reported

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
| `SPEC.md` | What the compiler implements today: the Phase 0 subset, stated exactly. |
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

- [SPEC.md](SPEC.md): what YEV is, what Phase 0 implements, and what is still open.
- [ROADMAP.md](ROADMAP.md): the phases of the language, from foundation to native backend.
- [docs/grammar.md](docs/grammar.md): the lexical rules and the grammar in EBNF.
- [docs/architecture.md](docs/architecture.md): how the compiler is put together.
- [docs/bootstrap.md](docs/bootstrap.md): how the compiler becomes a YEV program.
