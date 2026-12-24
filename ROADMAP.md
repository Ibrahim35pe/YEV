# Roadmap

The phases below take YEV from a working foundation to a language that compiles
itself and emits machine code. Each phase lists its goal, what it produces, and
the test that says it is finished.

- [x] **Phase 0: Foundation**
- [ ] Phase 1: Specification alignment and design freeze
- [ ] Phase 2: Data and the type system
- [ ] Phase 3: Modules and the package manager
- [ ] Phase 4: The standard library
- [ ] Phase 5: Self-hosting
- [ ] Phase 6: Native backend
- [ ] Phase 7: Application engines
- [ ] Phase 8: Developer tools

---

## Phase 0: Foundation (done)

**Goal.** A repository, a specification of principles, a roadmap, and a
bootstrap compiler that really runs programs, with tests and CI that prove it.

**Delivered.**

- Repository layout: `compiler/`, `docs/`, `examples/`, `tests/`, `tools/`.
- `README.md`, `README.ar.md`, `SPEC.md`, `ROADMAP.md`, and the grammar, the
  architecture and the bootstrap plan under `docs/`.
- A compiler in Rust: lexer, parser, AST, resolver, tree-walking interpreter,
  and the `yev` command line with `run` and `check`.
- The Phase 0 subset: `int`, `float`, `string`, `bool`, `null`; variables and
  assignment; arithmetic, comparison and logical operators; `if`/`else` and
  `while`; functions with parameters, return values and recursion; `print`;
  `//` and `/* */` comments; diagnostics with file, line, column and a caret.
- Six example programs, each with its expected output, executed by the test
  suite.
- CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo build`,
  `cargo test`.

**Done when.** `cargo test` passes locally and CI is green on GitHub. Both hold.

---

## Phase 1: Specification alignment and design freeze

**Goal.** Turn the principles in `SPEC.md` into the language's real
specification, and make the compiler match it. This is the phase that answers
the open questions, and it comes before any feature work, because every later
phase depends on its answers.

**Work.**

1. Write the language specification: type system, data types, memory model,
   modules, error handling, concurrency, numbers, text, and the FFI policy.
2. Freeze the lexical and syntactic surface: keywords, literals, the grammar,
   and the rules for Unicode identifiers.
3. Rewrite the Phase 0 compiler where the specification disagrees with it, and
   add the conformance suite that pins the specification down as tests.
4. Publish the language version policy: what a version number promises, and how
   breaking changes are announced.

**Done when.** The specification is complete enough that a second implementation
could be written from it alone, and the compiler passes the conformance suite
generated from it.

**Suggested order inside the phase.** Types first, because data, modules and
errors all depend on them; then modules; then the FFI and backend policy.

---

## Phase 2: Data and the type system

**Goal.** Give programs data structures and static checking.

**Work.** Lists, maps, tuples, records, enums and pattern matching, or whichever
subset the specification chooses; the static type checker with the inference the
specification asks for; mutability and aliasing rules; the type errors a
programmer actually reads.

**Done when.** The examples in the repository are typed and checked before
running, and a program with a type error is rejected with a diagnostic that names
the type it expected and the type it found.

---

## Phase 3: Modules and the package manager

**Goal.** Programs made of more than one file, and a way to share them.

**Work.** Modules and visibility, the build description of a project, the package
manager (`yev new`, `yev add`, `yev build`, `yev publish`), lockfiles, a registry
and the rules for reproducible builds.

**Done when.** A project can depend on a published package, build offline from a
lockfile, and be published with one command.

---

## Phase 4: The standard library

**Goal.** The libraries every program needs, written in YEV.

**Work.** Text, numbers, collections, files, time, processes, and the interfaces
to the application engines. Everything that can be written in YEV is written in
YEV; the host is reached only through the engines defined in Phase 7.

**Done when.** The examples and the compiler's own tools use the standard library
rather than builtins, and the library is documented.

---

## Phase 5: Self-hosting

**Goal.** The compiler is a YEV program.

**Work.** Port the compiler to YEV, stage by stage: lexer, parser, checker,
interpreter, then the command line. Keep the Rust compiler until the YEV compiler
passes the whole suite, then make the YEV compiler build itself.

**Done when.** The YEV compiler compiles itself, produces an identical compiler
from its own source (a fixed point), and passes the full test suite when built by
itself.

---

## Phase 6: Native backend

**Goal.** Machine code instead of interpretation.

**Work.** An intermediate representation, optimisation passes, a code generator
for the target list the specification chooses, the ABI, and linking. Decide
whether the backend emits machine code directly or goes through an existing
code-generation library, and record why.

**Done when.** Every example compiles to a native executable, the compiler's own
test suite passes when the compiler itself is compiled natively, and benchmarks
are published.

---

## Phase 7: Application engines

**Goal.** Everything an application needs beyond the language: windows, web
pages, mobile targets, data stores, graphics, sound, and the interfaces between
them and YEV code.

**Work.** Define what an engine is, which engines ship with YEV, and the stable
interface a YEV program uses. Engines are reached from YEV, and written against
the YEV ABI.

**Done when.** A real application, built only from YEV and the shipped engines,
runs on the targets the specification names.

---

## Phase 8: Developer tools

**Goal.** The tools a language is judged by.

**Work.** The formatter, the language server (completion, diagnostics, rename,
go to definition), the debugger, the documentation generator, the test runner,
and editor integration.

**Done when.** A new user can install YEV, create a project, get editor support,
format, test, debug and publish without leaving YEV.
