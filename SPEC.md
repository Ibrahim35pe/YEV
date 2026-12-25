# The YEV language specification

> **Where the specification is.** This file describes what the bootstrap compiler
> implements, exactly, and nothing more. The normative specification of the language
> is [`docs/spec/`](docs/spec/README.md): the merge of the two design documents
> written for YEV, one part per topic. Where this file and that specification
> disagree, the specification governs, and the disagreement is recorded in
> [`docs/spec/OPEN-QUESTIONS.md`](docs/spec/OPEN-QUESTIONS.md) with the phase that
> closes it. Section 5 below lists the questions the Phase 0 implementation left open;
> the mapping from each one to its answer, or to its still-open status, is in that
> file's Q-15.

**Status: Phase 0 draft.** This document states what YEV is, what the Phase 0
compiler implements, and which decisions are still open. Sections marked
**open** belong to the full language specification and are not settled by the
Phase 0 implementation: the code follows the specification, never the reverse.

---

## 1. What YEV is

YEV is a complete programming language of its own, not a wrapper over another
language. It owns:

- its **grammar** and the semantics of its constructs,
- its **compiler**,
- its **core**: the values, operators and control flow every program is built
  from,
- its **type system**,
- its **libraries**, including the standard library,
- its **application engines**: the runtime pieces an application needs beyond
  the language itself,
- its **package manager**,
- its **developer tools**: the command line, and later the formatter, the
  language server and the debugger,
- eventually a **backend that emits machine code**.

## 2. Independence and bootstrap

A language is not independent because of the language its first compiler happens
to be written in. It is independent when everything a program needs comes from
the language itself. Three rules hold:

1. **A YEV program is written in YEV.** Its source files, its libraries, its
   build description and its tools are YEV. There is no other language inside a
   YEV project.
2. **The host language of the bootstrap compiler is an implementation detail.**
   It is invisible in the language's semantics: it grants no extra types, no
   extra syntax, and no escape hatch into its own runtime.
3. **Anything a program needs that the language does not have yet becomes a YEV
   library or a YEV engine.** It does not become a dependency on another
   language's ecosystem.

The bootstrap path follows from those rules:

| Stage | Compiler | Written in | Compiles |
| --- | --- | --- | --- |
| 0 (now) | bootstrap compiler | Rust | YEV |
| 1 | YEV compiler | YEV | YEV |
| 2 | YEV compiler, self-hosted | YEV | YEV, including itself |

Stage 0 exists so that stage 1 is possible: a language has to run somewhere
before it can run itself. From stage 1 on, the Rust compiler is a build tool used
once to produce the first YEV compiler, and then no longer part of the language's
life. See [docs/bootstrap.md](docs/bootstrap.md).

## 3. Phase 0: the implemented subset

This section is normative for the version this repository builds. It describes
what exists today, exactly.

### 3.1 Program structure

A program is a single file of UTF-8 text. It contains top-level items, in any
order:

- **function declarations**, which do not run where they appear, and
- **statements**, which run from top to bottom when the program starts.

Functions may be called before their declaration. A function may read and assign
any global variable declared anywhere at the top level.

### 3.2 Lexical structure

- **Whitespace** separates tokens and is otherwise ignored.
- **Comments** are `// to the end of the line` and `/* block comments */`.
  `///` and `/** ... */` are documentation comments: still comments, so they
  change no meaning.
- **Identifiers** start with a letter or `_` and continue with letters, digits
  or `_`. Letters are Unicode letters, so identifiers may be written in any
  language, including Arabic.
- **Keywords** are reserved: `let`, `var`, `fn`, `return`, `if`, `else`,
  `while`, `true`, `false`. The rest of the reserved list in part 06 §6.2 is
  reserved too and is rejected as a name with `YEV1010`.
- **Integer literals** are decimal, `0b` binary, `0o` octal or `0x` hexadecimal,
  with `_` allowed between two digits, and must fit in a signed 64-bit integer.
- **Numeric suffixes** fix a literal's type: `255#UInt8`, `1.5#Float32`. The name
  must be a numeric type and the value must fit it.
- **Float literals** are digits, a `.`, and more digits, optionally followed by an
  exponent such as `e10` or `e-3`. `1.` is an error; write `1.0`.
- **String literals** are double-quoted UTF-8 text with the escapes `\n`, `\t`,
  `\r`, `\0`, `\\` and `\"`. Any other escape is an error. Text between
  `"""` delimiters is multi-line and keeps its line breaks and indentation.

### 3.3 Grammar

The full grammar in EBNF, and the operator precedence table, are in
[docs/grammar.md](docs/grammar.md).

### 3.4 Values and types

YEV is **statically typed**: a program is type-checked before it runs, and a value in a
place that wants another type is a compile error that names both types (`YEV3016`).
Part [07](docs/spec/07-types-and-values.md) is the normative text; this is the summary.

| Type | Meaning |
| --- | --- |
| `Bool` | `true` or `false` |
| `Int8`, `Int16`, `Int32`, `Int64`, `Int128` | signed integers of a fixed width |
| `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128` | unsigned integers of a fixed width |
| `Float16`, `Float32`, `Float64` | numbers with a fractional part |
| `String` | UTF-8 text |
| `Unit` | no useful value: what a function that returns nothing returns |
| `?T`, `Option<T>` | a value that may be absent |
| `Result<T, E>` | a value or a failure |

A whole number the context does not type takes `Int64`; a number with a fractional part
takes `Float64`. A conversion between numbers is written `x as T`, and its fallible
form is `x as? T`, which gives `?T`. There is no `null`: absence is `none` of an
optional type, and a `?T` is used as a `T` only after a check (`if (x != none)`) or
with a fallback (`x ?? 0`).

What this implementation does not have yet, and does not claim, is listed in part 07
§7.8.

### 3.5 Operators

| Operator | Operands | Result |
| --- | --- | --- |
| `+` | two numbers of one type, or `String` `String` | the sum, or string concatenation |
| `-` `*` `/` | two numbers of one type | the difference, product or quotient; whole-number division truncates towards zero; division by zero is an error |
| `%` | two whole numbers of one type | the remainder; `%` on a number with a fractional part is an error |
| `==` `!=` | two values of one type | equality; two different types are a compile error |
| `<` `<=` `>` `>=` | two numbers of one type | a `Bool` |
| `&&` `\|\|` | `Bool` `Bool` | a `Bool`, evaluated short-circuit |
| `!` | `Bool` | the negation |
| unary `-` | a signed number | the negation |
| `??` | an optional or a `Result`, and a fallback | the value inside, or the fallback |
| `as` `as?` | a number and a numeric type | the converted value, or `?T` for `as?` |

Two different numeric types are never mixed implicitly: `1 + 1.0` is refused, and a
program that means it writes `1 as Float64 + 1.0`. Integer arithmetic is **checked**
against the width of its type: a result outside that range stops the program with
`YEV4017`, never a silent wrap.

### 3.6 Statements

| Form | Meaning |
| --- | --- |
| `let name: T = expr;` | declare a name in the current scope with a type; it cannot be assigned to afterwards |
| `var name: T = expr;` | declare a variable in the current scope with a type; it can be assigned to afterwards |
| `const name = literal;` | bind a name to one literal value; it cannot be assigned to, and the initializer must be a literal |
| `name = expr;` | assign to an existing variable in the nearest scope that has it |
| `if (cond) { .. } else if (cond) { .. } else { .. }` | conditional execution; `cond` must be a `bool` |
| `while (cond) { .. }` | repetition; `cond` must be a `bool` |
| `return expr;` / `return;` | leave the enclosing function with a value, or with `Unit` |
| `{ .. }` | a block, which introduces a scope |
| `expr;` | evaluate an expression for its effect |

An assignment is a statement, not an expression: `let y = (x = 1);` is not
valid YEV.

### 3.7 Functions

A function is declared once, with a name, a fixed number of parameters, and a
body: `fn twice(n: Int32) -> Int32 { return n * 2; }`. Every parameter states its
type, and the result type is written after `->`; a function with no `->` returns
`Unit`. Parameters are passed by value. A function that returns without a value, or
falls off the end of its body, returns `Unit`. Recursion is allowed.

Call depth is limited to **200 frames**. Deeper recursion is reported as a
runtime error rather than crashing the compiler.

Functions are not values in Phase 0: they cannot be stored in a variable, passed
as an argument, or returned. A call must name a function directly.

### 3.8 Scopes

A new scope is created by a function body and by every block. A `let` declares
into the innermost scope and may shadow an outer name. Assignment updates the
nearest scope that already declares the name.

### 3.9 Builtins

`print(...)` writes its arguments to standard output, converted to text and
separated by a single space, followed by a newline. It accepts any number of
arguments, including none, and each argument must be a `Bool`, a number or a
`String`.

`some(value)` builds a `?T`, `ok(value)` and `err(value)` build the two halves of a
`Result`, and `none` is the absent value of an optional type.

### 3.10 Errors

The compiler reports one error per run, in four phases: `lex`, `parse`, `check`
(static checks before running) and `runtime`. An error carries the file, line,
column, the offending source line, and a caret under the offending span.

| Exit code | Meaning |
| --- | --- |
| 0 | the program compiled, and ran if `run` was given |
| 1 | the program failed to compile, or failed while running |
| 2 | `yev` itself was called incorrectly |

### 3.11 Command line

```text
yev run <file>      compile and run a program
yev check <file>    compile a program without running it
yev --version       print the language version
yev --help          print usage
```

## 4. What this version guarantees, and what it does not

Guaranteed today:

- no undefined behaviour is reachable from a YEV program: there are no pointers,
  no unsafe memory access, and no unchecked arithmetic;
- a program's behaviour depends only on its source text: there is no ambient
  state, no environment, and no library beyond the builtins;
- every example in `examples/` is executed by the test suite, so the documented
  behaviour is the tested behaviour.

Not guaranteed, because it does not exist yet: static types, memory control,
concurrency, performance characteristics, binary compatibility, and any promise
about the shape of a compiled artifact.

## 5. Open questions for the full specification

These decisions belong to the specification and are deliberately left open here.
Each one names what it will settle.

1. **Type system.** Static or gradual? Nominal or structural? Inference, and how
   far? Generics? Whether effects, nullability and mutability are part of types.
2. **Data.** Which built-in types: lists, maps, tuples, records, enums, sums,
   pattern matching. Which are values and which are references. How mutability is
   expressed.
3. **Memory.** Garbage collection, ownership, regions, or reference counting.
   How the choice shows up in the type system and in latency.
4. **Modules and packages.** The unit of a program, visibility, the module
   syntax, versioning, lockfiles, the registry, and offline and reproducible
   builds.
5. **Errors.** Exceptions, result values, or both. Whether failure is part of the
   type system, and how it interacts with cleanup.
6. **Concurrency.** Threads, actors, async, or none in the core. Whether it is
   the language's or a library's responsibility.
7. **Keywords and names.** Which natural language the keywords are written in,
   whether an Arabic keyword set is a first-class option, and the rules for
   Unicode identifiers and normalization.
8. **Numbers.** Which integer widths, whether arbitrary-precision integers or
   decimals exist, and how `int` and `float` mix.
9. **Text.** String indexing by byte, code point or grapheme, formatting and
   interpolation, and how text is encoded at the boundaries.
10. **Standard library scope.** What must be in the language itself, and what
    belongs to an official package.
11. **Application engines.** What an engine is concretely (interface, web,
    mobile, data, graphics), and the interface a YEV program uses to reach it.
12. **Backend.** Direct machine code or an intermediate representation, the
    target list, the ABI, and the FFI policy. If YEV may call into other
    languages, the specification must say how that keeps rule 1 of section 2
    true.
13. **Tooling contracts.** The formatter's output, the language server's surface,
    documentation comments, and the test framework's syntax.
14. **The bootstrap milestone.** Which subset must be self-hostable first, and
    how the compiler is proven equivalent across stages.
15. **Compatibility.** The versioning scheme, the deprecation policy, and when
    the language is allowed to break existing programs.

## 6. How this document changes

Phase 0 wrote this document from the implemented code, so that the repository
describes itself truthfully. From here the order reverses: the specification is
written first, the compiler follows it, and this document stops describing an
implementation and starts defining a language. When the full specification
arrives, the Phase 0 subset becomes its first chapter, and every open question
above is either answered in it or explicitly deferred to a later phase.
