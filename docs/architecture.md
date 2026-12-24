# Architecture

The compiler is one Rust crate, `compiler/`, with no dependencies. It is split by
phase of compilation, so each phase has one job and one file.

```text
 source text
     |
     v
  lexer.rs      characters -> tokens (token.rs)
     |
     v
  parser.rs     tokens -> syntax tree (ast.rs)
     |
     v
  resolver.rs   static checks: names, arity, duplicate declarations
     |
     v
  interp.rs     walks the tree and runs the program
     |
     v
  standard output
```

## Modules

| File | Responsibility |
| --- | --- |
| `main.rs` | The `yev` command line: argument handling, reading files, printing diagnostics, exit codes. |
| `lib.rs` | The public entry points: `compile()` for `yev check`, `run()` for `yev run`, and the crate's module list. |
| `source.rs` | A source file and the byte-offset to line/column mapping that diagnostics need. |
| `span.rs` | `Span`: a byte range into a source file. Every token and AST node carries one. |
| `token.rs` | `TokenKind` and `Token`: the vocabulary the parser reads. |
| `lexer.rs` | Turns source text into tokens, including string escapes, numbers and comments. |
| `ast.rs` | The syntax tree: `Program`, `Item`, `FnDecl`, `Stmt`, `Expr`, and the operator enums. |
| `parser.rs` | Recursive-descent parser, one function per precedence level. |
| `resolver.rs` | Static checks that run before execution: undefined variables, unknown functions, wrong argument counts, duplicate declarations, `return` outside a function. |
| `interp.rs` | Tree-walking interpreter: scopes, function calls, operators, the `print` builtin, and runtime errors. |
| `value.rs` | The runtime values and how they convert to text. |
| `diagnostic.rs` | `Diagnostic`: phase, message, span, and the rendering with a source excerpt and a caret. |

## Design decisions

**A hand-written parser, not a parser generator.** The grammar is small, the error
messages matter more than the code saved by a generator, and a hand-written parser
has no build-time dependency. Each precedence level is a function, which makes the
operator table in `docs/grammar.md` and the code read the same way.

**Spans everywhere.** Every token, every expression and every statement keeps the
byte range it came from. A diagnostic can therefore underline the exact
expression that failed, in every phase, including at runtime. There is no case
where the compiler knows something is wrong but not where.

**Checks before execution.** `yev check` and `yev run` share the same front end:
lex, parse, resolve. `run` simply continues into the interpreter. This keeps one
definition of "a valid program" and makes `check` cheap for editors and CI.

**One error per run.** Phase 0 stops at the first error. That is a deliberate
limit, not an oversight: recovering from errors and reporting several at once is a
feature of a mature compiler and needs the error-recovery work that comes with
the type checker in a later phase.

**A tree-walking interpreter.** Phase 0's goal is a language that really runs
programs, with the fewest moving parts that can be honest. Bytecode and a native
backend are Phase 6; the interpreter's interfaces (`Value`, `Flow`, the scope
stack) are the ones a bytecode compiler would need anyway.

**Checked integer arithmetic.** `+`, `-`, `*`, unary `-`, `/` and `%` on integers
use the checked operations, so overflow is a reported error instead of a wrap. A
language whose arithmetic silently wraps is a language whose programs silently
lie; Phase 0 refuses to do that, and the specification can revisit the rule with
data.

**No dependencies.** The crate uses only the Rust standard library. A language's
first compiler should be readable end to end, and every dependency it does not
have is a dependency its users do not inherit.

**Values are cloned, scopes are a stack.** The interpreter keeps a stack of
scopes, each a map from name to value, and clones values on read. It is simple and
correct, and it is slow in a way that Phase 0 does not care about; the
performance work belongs with the backend.

## The error model

A `Diagnostic` carries:

- a **phase**: `lex`, `parse`, `check` or `runtime`,
- a **message**: one lowercase line, naming what was expected and what was found,
- a **span**: the source range to underline.

`Diagnostic::render` turns it into:

```text
error[parse]: expected `;` at the end of the `let` statement, found end of file
  --> examples/broken.yev:1:16
  |
1 | let answer = 42
  |                ^
```

The rendering is the only place that knows about line numbers and carets, so every
phase produces the same shape of error.

## Testing

Three layers, all run by `cargo test`:

1. **Unit tests** in each module (`#[cfg(test)] mod tests`), next to the code they
   cover: the lexer's tokens and its error cases, the parser's precedence and
   syntax errors, the resolver's checks, the interpreter's semantics and runtime
   errors.
2. **Integration tests** in `compiler/tests/`: `examples.rs` runs every program in
   `examples/` and compares it with `examples/expected/<name>.out`; `cli.rs` runs
   the built binary and checks its output, its diagnostics and its exit codes.
3. **A doctest** in `lib.rs`, so the example in the crate documentation is compiled
   and executed too.

## How to add a language feature

1. Write the change into `SPEC.md` and `docs/grammar.md` first. The specification
   leads; the compiler follows.
2. Add the token, if the feature needs one, in `token.rs`, then lex it.
3. Add the AST node in `ast.rs`, then parse it in `parser.rs`.
4. Add its static checks in `resolver.rs`.
5. Implement its meaning in `interp.rs`.
6. Add unit tests in each module you touched, an example in `examples/` with its
   expected output, and, when the CLI changes, a test in `compiler/tests/cli.rs`.
7. Run `bash tools/check.sh`, which is what CI runs.

## How to add an example

Create `examples/<name>.yev`, run it with `yev run`, and save its output as
`examples/expected/<name>.out`. The test suite fails until both files exist, so an
example can never drift from its documented output.
