# Roadmap

This plan is derived from the specification in [`docs/spec/`](docs/spec/README.md),
not from convenience. Every phase names the specification parts it implements, the
tests that prove it is done, and the phases it depends on. A phase is finished when
its acceptance tests pass in continuous integration on the pushed commit, not when
its code is written.

Phase 0 is done. The plan starts at Phase 1.

## The phases

| Phase | Goal | Specification | Depends on | State |
| --- | --- | --- | --- | --- |
| 0 | Foundation: a compiler that really runs programs | none (before the specification existed) | — | done |
| 1 | Specification baseline and the conformance harness | [06](docs/spec/06-lexical-structure.md), [26](docs/spec/26-governance-and-versioning.md) | 0 | done |
| 2 | The type system core | [07](docs/spec/07-types-and-values.md), [12](docs/spec/12-errors-and-contracts.md) §12.2 | 1 | done |
| 3 | Data types and pattern matching | [07](docs/spec/07-types-and-values.md) §7.2, §7.5, [09](docs/spec/09-object-model.md) §9.1, [10](docs/spec/10-control-flow-and-patterns.md) §10.2, §10.3 | 2 | done |
| 4 | Functions in full: generics, traits, closures | [08](docs/spec/08-functions-and-expressions.md), [09](docs/spec/09-object-model.md) §9.1–§9.3, [07](docs/spec/07-types-and-values.md) §7.2, §7.9 | 3 | complete; the review round that closed it is in `docs/reviews/`; `Iterator<T>` and the lazy chains moved to Phase 5, `sealed` to the module phase |
| 5 | Memory and ownership | [11](docs/spec/11-memory-and-ownership.md) | 4 | complete; the record is part 11 §11.5 and `docs/reviews/phase-5-complete-evidence.md`; borrows carry one lifetime, so a reference with a named lifetime, an owning container and an owning parameter moved to later phases |
| 6 | Errors and contracts | [12](docs/spec/12-errors-and-contracts.md) | 5 | complete; the record is part 12 §12.8 and `docs/reviews/phase-6-complete-evidence.md`; `throws`, `try`/`catch`, invariants and the verification engine wait for Q-02 and for the type engine |
| 7 | Modules, packages and the build system | [05](docs/spec/05-projects-modules-and-imports.md), [15](docs/spec/15-packages-and-supply-chain.md), [22](docs/spec/22-tooling.md) §22.1 | 6 | accepted; the record is part 05 §5.6 and `docs/reviews/phase-7-complete-evidence.md`; packages, a lock file and the registry are not built and wait for the phase that brings them |
| 8 | The standard library core | [20](docs/spec/20-standard-library.md) §20.1–§20.11 | 7 | accepted at `73f0e98`; `yev.collections`, `yev.math` and `yev.text` are built, on the text primitives `text_length`, `text_slice` and `text_byte`, and the verdict is `docs/reviews/phase-8.md`; the rest of part 20 is not built |
| 8B | The rest of the standard library | [20](docs/spec/20-standard-library.md) §20.6–§20.11 | 8 | not started, and the tree measures what that costs: `compiler/library/yev/` holds four modules - `core.yev`, `collections.yev`, `math.yev`, `text.yev` - and nothing for `io`, `json`, `data`, `net` or `time`, and a program that imports the library runs under the interpreter and does not build (`YEV5016`, a generic function the back end refuses). Phase 8 built `yev.core`, `yev.collections`, `yev.math` and `yev.text`, and the rest of part 20 is a note in its state rather than work with an owner. This row is that owner: `yev.io` beyond reading one file, `yev.json` and `yev.data`, `yev.net`, `yev.time`, and the parts of `yev.text` and `yev.collections` §20.2 and §20.3 name and the build does not carry. Done means each module is a YEV module the build carries, with a project test per module, and a program that imports one compiles to a binary as well as running - which today it cannot, because `yev.core`'s traits are generic and the back end refuses a generic function (`YEV5016`) |
| 9 | Concurrency | [13](docs/spec/13-concurrency.md) | 8 | accepted at `9aa2fdd`, and the verdict is `docs/reviews/phase-9.md`; the queue, cancellation with a checkpoint between a running task's statements, statement-level `await`, `Task<T>` with its result, the boundary rule for a `File` and a `TaskGroup`, the task tree, `TaskGroup`, and a parent that does not finish before its children are built; `Channel`, `Stream`, `async` and `actor` are Phase 9B's |
| 9B | The resumable interpreter and the waits built on it | [13](docs/spec/13-concurrency.md) §13.3, §13.5, [20](docs/spec/20-standard-library.md) §20.10 | 9 | finished; a task's state is a stack of frames, a call to a function that may suspend pushes one, `await` in a called function suspends and resumes there, `async` is a keyword and the property travels with the value, with `YEV3140` and `YEV3141` as its refusals, a loop at the top level of a frame's body keeps its position, `sleep` waits on the queue's clock, `Channel<T>` carries values between tasks with `send` and `receive` as waits that keep the loop's position and are refused inside a bigger statement (`YEV4074`), an actor is a task looping on `receive` with its state a name in the body's scope (§13.5.8), `Stream<T>` is the receive-only view of a channel with `stream` and `next` (§13.5.9), and `with_timeout` runs an operation as a task with a deadline, answers `none` when the time is out and stops the tasks the operation started (§13.5.10); the record is `docs/reviews/phase-9-evidence.md` |
| 10 | Metaprogramming and reflection | [14](docs/spec/14-metaprogramming-and-reflection.md) | 9 | finished; attributes with a closed registry and the placement rule `YEV2048`, `@deprecated` refused at every use of the name (`YEV3151`–`YEV3153`), `@derive(Eq)` generating `equal` and printed by `yev derive <file>` (`YEV3154`), `@reflect` printed by `yev metadata <file>` (`YEV3157`, `YEV3158`), and hygienic macro rewrites expanded before the program is checked (`YEV3160`–`YEV3165`); the record is `docs/reviews/phase-9-evidence.md`, which is phase 9's evidence file and not this phase's, and `docs/reviews/` holds no file whose subject is phase 10, so this phase has no review of its own; and its third Acceptance item, a release build with reflection disabled producing a smaller artefact that a test measures, is held nowhere - the "Recorded for a later phase" table hands it to Phase 11, and Phase 11 is closed without it |
| 11 | YIR and the first native back end | [16](docs/spec/16-compiler-and-ir.md), [31](docs/spec/31-independence-and-native-toolchain.md) §31.2 | 10 | done: YIR and the validator that refuses a module violating a rule, the lowering, four optimisation passes, and a native back end over the subset §16.5 lists — instruction selection, legalisation by refusal, frame construction, encoding through the host's assembler and linker, the stopgap part 31 §31.3–§31.6 replace, a line table in a debug build, unwind information for every function, and a first-cut register allocator that keeps one register's worth of constants out of their slots. Not in this close: more registers, the callee-saved ones with their save and restore, and a slot-free path for fused values, which are the allocator's next increment; and the three profiles that are refused by name. What the phase built and what it moved out is in [docs/reviews/phase-11.md](docs/reviews/phase-11.md) |
| 12 | Assembler, linker, ABI and object formats | [31](docs/spec/31-independence-and-native-toolchain.md) §31.3–§31.6 | 11 | done: YMA's text, its parser and its length table over the 2,085 distinct instruction lines the back end emits (`compiler/tests/yma-lengths.txt`, one line per distinct line, measured on this tree; `YEV6001`–`YEV6006`); the encoder, held to the host's bytes over those same lines; an ELF64 relocatable object the host's `ld` links (`YEV6007`–`YEV6013`), with `.eh_frame` and a `.note.yev` note carrying the object format's version (`YEV6021`); the YEV Linker, which reads an object and refuses one it cannot date, resolves names across objects and writes a link map (`YEV6014`–`YEV6019`), and places the sections at 0x400000 in segments by permission with `_start` as the entry and a non-executable stack (`YEV6020`, `YEV6025`, `YEV6026`); and the phase's acceptance sentence: every one of the 142 cases the back end emits runs linked by this assembler and this linker and answers what the interpreter answers. Not in this close: the ABI document, the disassembler, shared libraries and incremental linking. `yev build` no longer shells out to the host's `as` and then `ld`: since `f93a4f4` it parses the YMA text, writes the object with `elf::object_keeping_locals` and links with `linker::link`, and `compiler/src/main.rs` runs no host tool at all; and the line table is in the object (`.debug_line`, `compiler/src/elf.rs`). The tree holds 1,039 `#[test]` functions - 232 in `compiler/src` and 807 in `compiler/tests` - where this cell said 527 tests |
| 13 | Self-hosting and the reproducible bootstrap | [31](docs/spec/31-independence-and-native-toolchain.md) §31.8 | 12 | in progress, and this is what the tree carries of it: item (1) is `docs/bootstrap/subset.md` with the probe that holds it, and item (2) is the lexer in `bootstrap/lexer/`, which `docs/bootstrap/tokens.md` holds to Stage 0's tokens; and the parser's target is written down as `yev ast <file>` with `docs/bootstrap/ast.md` and `compiler/tests/bootstrap_ast.rs` holding it, which is the form the parser in YEV will be compared against rather than the parser itself, and the parser in YEV is `bootstrap/parser/parse.yev`, which reads the token form, writes it back and prints the tree it read in that form, held by `compiler/tests/bootstrap_parser.rs` to every stream and every tree Stage 0 writes: it covers all 524 of the corpus's 563 programs that Stage 0 answers, and the other 39 are refused by Stage 0 before there is a stream or a tree, so they are not measured; every line of a covered case is compared, so a case is held to its header, its statements, its patterns, its items and its expressions together rather than to a header alone; three cases were added to the corpus to turn stated boundaries into watched ones - a trait with two type parameters, a conversion to a type that takes arguments and a call through a parenthesised value - and a fourth turned out not to be a boundary at all, because the language has no positional field; the test carries two guards of its own, that a case it does not answer stops at a boundary Stage 0's tree shows and that every family of line the parser writes is one the comparison collects, which is what a silently dropped line cost a case to learn; `docs/bootstrap/parser.md` says what the form is and which shapes the corpus does not carry; and the resolver's target is written down after it, as `yev resolve <file>` with `docs/bootstrap/resolve.md` and `compiler/tests/bootstrap_resolve.rs` holding it - the scopes the pass opened, the names each binds, every place a name is read with the binding it resolved to, and the items the file declares, over the 465 of the 563 programs the pass answers, with 1036 scopes, 863 bindings, 3634 uses and 348 items pinned; and the resolver in YEV is `bootstrap/resolver/resolve.yev`, which reads the same token form and answers the whole of that form - the file's own scope, the scope each function's body opens with the parameters it binds, every statement the walk reaches, the items it declares, and every read with the scope it was found in and the binding it resolved to - held by `compiler/tests/bootstrap_resolver.rs` to Stage 0's scopes over all 465 cases the pass answers, named one by one in the test, and to its 863 binding lines and 348 item lines over all 465, the same number the form writes over the same 465 cases - it read 838 for as long as the comparison covered 450 of them, and the two cases it left out carry the six bindings between them - with the reads written by name, span, the scope each was found in and the binding it resolved to over all 465 of those cases, 3634 reads; and the checker's target is written down after it, as `yev types <file>` with `docs/bootstrap/check.md` and `compiler/tests/bootstrap_check.rs` holding it - the diagnostics the compiler raises, 269 of them over the 259 of the 563 programs it refuses, each named by its code and its span and held to the ones the human report names, in the same order, and the types the checker gave - 151 lines over the 102 of the 304 programs it accepts, nine distinct types, in the order the expressions are written; the checker in YEV is `bootstrap/checker/check.yev`, which answers sixteen of the twenty-two codes over the fifty-six cases named in `compiler/tests/bootstrap_checker.rs` - a program that declares `main`, a macro declared twice, an attribute written twice, an `import` in a file on its own, a macro call naming a name no macro declares, a macro call that passes a number of arguments its macro does not take, and a declaration or a case that takes a builtin's name, a name read where no scope binds it, four ways of assigning to a name bound once, and a pattern naming a case the program does not declare - and raises nothing over the 304 programs the compiler accepts, and its walk opens the scopes the resolver's walk opens and binds the names it binds - the same lines, in the same order, over the 465 cases the resolver answers, 1036 scopes, 863 bindings and 3634 reads with the binding each resolved to, and its type table is held to `yev types` over the 78 cases it claims, 118 of the form's 151 lines, with a corpus-wide guard that it writes no type line the form does not over all 102 cases that carry a table; it is held first to the 52 of the 220 refusals the checker decides that a walk with names, scopes, signatures and the item table can decide, with the other 168 named as unclaimed, and to 4 parse-phase refusals - the attribute ones, `YEV2048` - which the parser refuses before a scope exists and which no walk of scopes can decide, so the 56 cases it names come from two sets and each set is named with its count, and the count belongs to `compiler/tests/bootstrap_checker.rs`: this cell should quote that test rather than restate it, because a number restated in prose is unguarded until something computes it, and the corpus's own ledger of refusals, read off the files beside the cases rather than off a run: 328 of them - 24 the lexer's, 16 the parser's, 220 the checker's and 68 a run's - which is not the census's `checker` fate of 259, because that counts what the compiler refuses at the reader and the checker when it is run, and the one case whose bytes are not UTF-8 is counted there as not a program rather than as a refusal; four of the twenty-two codes are measured and blocked rather than unstarted: `YEV3016`'s argument group, where a call's argument is held to the type its parameter declares - one case landed, the argument passed to a value of function type - and three wait on a method's parameters, a struct construction's fields, and a mismatch written inside a function type itself, each named with what it needs; and a richer type table - the type of every expression and of every binding - is a named follow-on item and not a gap in that form: it is its own decision, after this phase closes and after the lowering and Stage 2's fixed point, which prove more than a wider table would, and the reference implementation is not widened while the match against it is being built; item (4) — the lowering and the back end in YEV — is built: `docs/reviews/phase-13.md` is the review that landed it and `docs/bootstrap/stage-13.md` is the account, and its number is that the walk lowering the compiler's own source writes the same lines `yev lower` writes, 62 of 62, 0 diff lines, measured on that chain's own tree. Item (3), the checker in YEV, is partly built: sixteen of the twenty-two codes over the forty-three cases above, with the rest named as unclaimed. Items (5) to (7) — the fixed point, the conformance suite run by the Stage-2 binary, and the clean rebuild — are not built. Stage 1 is the compiler's own parts written in YEV and built by Stage 0, Stage 2 is that compiler building itself to a fixed point, and Stage 3 is the rebuild in a clean environment with the trust chain written down. The list, in the order the parts depend on each other: (1) the subset of YEV the compiler source may use, stated before the source and held by a probe until there is a source to hold; (2) the front end in YEV - source loading, the lexer and the parser - answering the same tokens and the same trees as Stage 0 on the corpus; (3) the checker in YEV, answering the same diagnostics with the same codes and spans; (4) the lowering and the back end in YEV, emitting the same YMA text as Stage 0 for every case; (5) Stage 2, the fixed point: Stage 1 builds the compiler, the result builds it again, and the two binaries are byte-identical; (6) the conformance suite run by the Stage-2 binary, with no semantic difference; (7) Stage 3, the clean-room rebuild with the fingerprints of Stage 0's tools and the trust chain in `docs/bootstrap/`. Nothing beyond those seven. Two prerequisites of item (2), named because the front end cannot be written without them and they sit inside it rather than beside it: the back end reaches `text_length`, `text_slice` and `text_byte`, which the language has had since the phase that built text and the lowering does not emit; and part 20 gains `read_bytes(path) -> ?List<Int64>`, because a compiler is handed a file and reads its bytes, an optional because a missing file is ordinary, and bytes because a primitive that pre-decided an encoding would put that decision in the wrong place. Both arrived in phase 13, neither changes the meaning of anything already specified, and each says in the specification why it is the shape it is. A prerequisite of item (5) met in phase 13 and named here so it is not read as a convenience: `yev build <dir>` builds a project, which it did not - it read the directory as a file and stopped with `YEV1000`. Stage 1 is a project and Stage 2 is that compiler building it, so a directory that cannot be built is a hole on the path of the fixed point. A candidate increment for after this close, named so it is not lost: an in-place `push` for a uniquely owned list, which would lift the n²/2 arena cost part 16 §16.5 measures and records. It is finished after row 14, not before it |
| 13B | The Unicode tables the bootstrap lexer needs | [06](docs/spec/06-lexical-structure.md) §6.2, [31](docs/spec/31-independence-and-native-toolchain.md) §31.8 | 13 | built and closed at `aa2dcf3` / tree `b408261d`: the push route fetched both UCD files from unicode.org and compared them with the checked-in copies byte for byte, and confirmed the long-sweeps job ran the ignored sweep rather than skipping it. The scan carries the Alphabetic and Numeric properties as two range tables, written into `bootstrap/lexer/scan.yev` by `tools/unicode/gen.py` from `UnicodeData.txt` and `PropList.txt`, version 18.0.0 of the Unicode Character Database, both checked in beside the script, so the table is reproduced without a network and `--check` fails if the scan and the data disagree. `the_scan_unicode_table_is_rusts_alphabetic_property` holds every range's first and last codepoint and the codepoint on each side of it to `char::is_alphabetic()` and `char::is_numeric()`, and the ignored `every_codepoint_is_the_one_unicode_calls_alphabetic`, run by the long-sweeps job, holds all 1,114,112 of them. `let été = 1;` and `مرحبا = 1;` lex the same on both sides and `let € = 1;` is a stop on both, which is the class this row was opened for |
| 14 | Debugger, YDI and the developer tools | [22](docs/spec/22-tooling.md), [23](docs/spec/23-testing-debugging-and-performance.md), [31](docs/spec/31-independence-and-native-toolchain.md) §31.7 | 13 | done, and this is what the tree carries of it: a debug build writes YDI beside the program and `yev ydi` reads it back, the format is at version 7 (`compiler/src/ydi.rs`, `YDI_VERSION: u32 = 7`) and carries the line of every instruction, the scopes and the names they bind, where a value lives in the frame, where each slot's bytes begin in the object the assembler wrote, and the spawn site of every task — the byte map held against the assembler's own symbol table for every slot of every program the conformance suite runs. The formatter is complete: `yev format` in place, `--check` and `--stdout`, idempotent over all 580 `.yev` files of the repository in memory (`compiler/tests/format.rs` pins 580 files, 535 of them carrying a comment and 2,950 comments between them), with every comment kept and the token stream unchanged (`docs/format.md`). The debugger debugs the interpreter — `yev debug`, a breakpoint on a line stops the run, a name is read at the stop, the task tree is displayed, and the run continues to completion (`docs/debugger.md`); stepping (`--step`) stops on the statements that follow a stop, a watchpoint (`--watch`) stops when the value bound to a name changes and not when the line that assigns it runs, and the stack is printed as a list of frames with the names each frame owns and no other frame's; a script (`--script <file|->`) gives the loop its commands between stops - the same breakpoint list, the same watch list and the same step count the flags set, with an unknown command reported and the run finishing - and the native debugger is row 14B. The doc generator is built: `yev doc <file|dir>... [--out <dir>] [--check]` writes one Markdown page per source file and an index, describing the types as they are written rather than as the checker infers them, with `--check` following the formatter's contract - 0, 3 with the paths, 1 for a file it cannot read or compile, and it never writes (`docs/doc.md`). The linter is built: `yev lint <file|dir>... [--allow <code>]... [--deny <code>]...` reports what its two rules find in a program the compiler accepts, in `YEV7xxx`, with the severity as the word in front of the code and two ways to silence a lint - `--allow` for a run and `// allow(<code>)` in the source - and the prefix table in `docs/diagnostics.md` gains the `YEV5xxx` row it was missing (`docs/lint.md`). The language server's query layer is built: `yev lsp <file> --at <line:column> (--definition | --references | --completion)` answers from the record `resolve` returns, the position a 1-based line and character column, and a name that is a function or a builtin has no declaration in the file (`docs/lsp.md`). The server is built: `yev lsp --stdio [<project-dir>]` speaks the protocol on standard input and output - `Content-Length` framing, `initialize`/`shutdown`/`exit` with the exit codes the protocol asks for, definition, references and completion answered from the buffers the client opened or from disk, an id echoed with the type it arrived with, a request that cannot be parsed answered `-32700` with a null id rather than dropped, and a document that is neither open nor readable answered `-32803` with the connection left working; and the compiler's diagnostics published for a document when the client opens, changes or closes it - the protocol's own fields, the code and its link target, the message alone, and the parser's one error rather than an empty list for a file that does not parse, with a file changed on disk deliberately not watched (`docs/lsp.md`). The test runner is built: `yev test <file|dir>... [--test <name>] [--filter <text>]` runs every function marked `@test` - a test takes nothing and answers nothing, and the attribute is refused otherwise - each one on its own, with the program's own statements run before every test and a program that stops before the suite reported once as that rather than as every test's failure; a test's name is written and flushed before it runs, so a run the process cannot survive still names the test that did it; a name two files share is refused and both are listed, a filter says how many it matched, and a path with no test in it is a usage error rather than a pass (`docs/test-runner.md`). The profiler is built: `yev profile <file> [--top <n>]` reports each function's calls, total time, self time, share and statement count, from the interpreter rather than from the compiled binary - time is read at the statement boundary the debugger uses, so the number is what the interpreter spends and the doc says so in its first paragraph; a recursive call is counted once per call with its time subtracted from its caller's self time once; a program that does not finish is stopped by the step budget and its table printed before the diagnostic; and a run shorter than a hundred clock resolutions or a millisecond is qualified above the table with the resolution it measured, rather than suppressed (`docs/profile.md`). Nothing in this row is unbuilt now |
| 14B | The native debugger | [31](docs/spec/31-independence-and-native-toolchain.md) §31.7 | 14 | closed. The technique is the cooperative trap, not ptrace: `Block.lines` carries a line per instruction, so the emitter writes `call yev_break` before the first instruction whose line is a breakpoint, and the hook preserves the flags, every register it touches and the stack's alignment, so a debug build with a breakpoint prints the same output and exits with the same status as one without. A stop prints the line, the function, and every name in scope with its value, read at the offsets YDI's `places` gives: an integer, a `Bool` and a `String` are rendered, a handle prints `File (owned)` or `File (moved)`, any other type prints as its type, a name whose binding has not run prints `not yet bound at this line` from the source line the record carries for it, and a value the allocator kept in a register prints `kept in a register, not in the frame`. `--step` traps every line the module carries; `--watch <name>` stops when the value changes rather than when the line runs, with a word of `.bss` per name for the value and one for whether it has been written, so a first store of zero stops and a repeated value does not, and a name whose every binding is in a register is refused at build time rather than built and left to never fire (`docs/debugger.md`). The back end compiles a handle for this to describe: `open`, `create`, `read_text` and `write_text`, with the scope that opened a handle closing it when the scope ends - on the fall-through, on a `return`, and on a `break` or a `continue`, each held by a test that runs out of descriptors without it - and a name whose handle moved written -1, which is what the stop reads (`compiler/tests/native_handle.rs`, `compiler/tests/native_break.rs`). What this row does NOT do, and a reader of it should not assume: breakpoints are chosen at build time, so there is no attaching to a running process; there is no `released` state in a stop, because a released handle's scope has ended and no name for it is in scope at any stop; and a stop reads the frame it stops in, so a task's own frame is printed only when the stop is inside that task. A write that fails part way through a large text is emitted and untested: provoking it needs a filesystem that fills mid-write.
| 15 | Core, runtime and the target matrix | [17](docs/spec/17-core-and-runtime.md), [25](docs/spec/25-platform-targets-and-packaging.md) | 13 | in progress, and the phase's own acceptance is not met - this cell said done and nothing in the tree holds that word: `docs/reviews/` holds no file whose subject is phase 15 and its section carried no State paragraph, so the word was the only status. What the tree carries: the core's contract is `docs/bootstrap/core.md`, held by `compiler/tests/core_contract.rs` to the assembly the back end emits rather than to the document; two targets are named - `yev build --target x86_64-unknown-linux-gnu` and `yev build --target aarch64-unknown-linux-gnu` both build, and every other name in §25.1's matrix is refused by `YEV6027`, which names both targets the compiler does build; a freestanding build is real: `--freestanding` writes `yev_arena: .space 0` and `yev_heap: .quad 0`, an integer-only program links and runs, and a program that allocates is refused with `YEV6028` naming the function and the line of its first allocation, with the classification exhaustive over the builtin registry rather than listed beside it; the readiness report is `yev release --readiness <platform>`, which measures its own tree (`YEV6031` refuses a report asked for a tree it did not measure, `YEV6032` a tree it cannot read), passes for `linux` by building a program with this binary and running it here, and reports the other seven as not ready with the SDK, toolchain or signing identity each one needs; and the memory model is decided: one arena, a link-time size with a measured ceiling, and no run-time knob, with the self-hosting walk's own need measured at between 768 and 769 MiB in `docs/bootstrap/limits.md`. The phase's number is the platforms whose readiness report passes in this tree, 1 of 8. Its Acceptance asks that every declared target has a build in continuous integration and a reproducible artefact, and neither holds: `.github/workflows/ci.yml` is one `ubuntu-latest` job that formats, lints, builds and tests plus a second job of the long sweeps, so no target has a build of its own there, and the `reproducible` profile of part 16 §16.4 is still refused by name, so nothing pins a build's bytes. |
| 16 | The interface framework and the UI engines | [19](docs/spec/19-user-interface.md), [18](docs/spec/18-engines.md) | 14 | in progress, and this cell states the phase's status and only that. Stage 16 closed and was reviewed at `0cc2fc3` in `docs/reviews/phase-16-3.md` - "This is the close of stage 16", verdict "The stage holds", with the second review covering items 0 to 5 at `80fdd39` and this one the checkpoint, the catalogue decision, the natural shape, the multi-slot return convention, the 31 deliveries and the guard that ties a delivered row to the node it builds; 36 rendered rows matched to the 36 delivered catalogue rows; 901 passed over 76 result lines, 0 failed - so the record corrections, the component tree and its render, the accessibility record, reactive state, layout and the mask predicate are on main. The catalogue is 36 of the 79 components delivered, which `compiler/tests/ui_catalog.rs` asserts ("36 of the 79 are delivered, and the count moves when the library does") and `docs/bootstrap/ui-catalog.txt` carries as 36 delivered and 43 not-delivered; the "5 of 79" this cell said is `docs/bootstrap/stage-16-catalogue-decision.md`'s opening snapshot - 5 delivered, 31 expressible, 43 with a reason - which is the decision the stage was opened with and not what the library delivers. Open in the phase, none of it in the tree: the animation engine, the theme system, localisation and RTL, a semantics tree (every element carries an accessibility record and no test walks a tree), virtualisation, the navigation engine with routes, deep links and state restoration (`NavigationStack` and `TabBar` are components only), the rendering engine with two-dimensional drawing, the resource engine, the input engine, the application model and the Studio preview. Three of the phase's four Acceptance items are not held: the multi-screen application with a virtualised list and an accessible form, the accessibility test that walks the tree, and the Arabic right-to-left test. The review also records one claim nothing holds - the census, which no test would fail if it were wrong - so the stage's numbers are its reviewer's measurements rather than a guard. The row said "not started" while those commits were on main |
| 17 | Mobile platform and the platform bridges | [32](docs/spec/32-mobile-platform.md), [21](docs/spec/21-interop-and-platform-boundaries.md), [24](docs/spec/24-security-privacy-and-accessibility.md) | 16 | in progress, and this is the phase's status: the capability seam (`bootstrap/mobile/capability.yev`, twelve capabilities), the permission broker (`permission.yev`, seven states, every capability answered for every state, 84 cases), the lifecycle contract (`lifecycle.yev`), the data policy (`data.yev`), the adapter seam (`adapter.yev`) and the refusal path (`refusal_is_not_fatal.yev`) are built - six files, 640 lines, held by fourteen tests over `compiler/tests/mobile_{adapter,api,capabilities,data,lifecycle,permissions}.rs`; `docs/mobile/api.md` fixes the 18 interfaces of part 32 §32.7 and says in its second paragraph that it implements none of them, which is a sentence about that document and not about the tree: one of the eighteen, `Device.capabilities()`, is answered on the arm by `bootstrap/mobile/capability.yev`, which is emitted and run and whose twelve-line report is held to the interpreter's, and the other seventeen are implemented nowhere; and the AArch64 back end the pipeline needs is in the tree - `compiler/src/aarch64.rs`, `compiler/src/native_arm64.rs`, `compiler/src/target.rs`, 133 tests over `compiler/tests/aarch64_{encoding,print,program}.rs`, with CI installing `qemu-user` to run what it assembles - so `yev build --target aarch64-unknown-linux-gnu` produces a file. Not built, and each is what the phase's acceptance needs: seventeen of the eighteen interfaces of §32.7 are implemented nowhere, `Device.capabilities()` being the one that answers; no Android or iOS adapter, only the refusal path tested; no notifications or deep links; no local database, secure storage, network or offline sync; no background scheduler; no privacy manifest or SBOM; no release manager or signing; no reference application (YEV-ACC-20); and Q-07, the Mobile IR question, is still open, which the phase's section says stops it at the first item that needs a second pipeline layer. Part 32 §32.10 still says nothing in the part exists, which the tree contradicts; that mismatch is recorded as Q-26 in `docs/spec/OPEN-QUESTIONS.md` |
| 18 | Engines beyond the core | [18](docs/spec/18-engines.md) (P2 and P3 engines), [20](docs/spec/20-standard-library.md) §20.13–§20.17 | 17 | not started |
| 19 | The host out of the path a project needs | [01](docs/spec/01-vision-and-scope.md) §1.1–§1.2, [31](docs/spec/31-independence-and-native-toolchain.md) §31.8 | 13 | not started; it owns the host toolchain out of the path a project needs, and the self build is Phase 13's, so the two do not repeat each other |
| 20 | The vocabulary frozen for release 1.0 | [06](docs/spec/06-lexical-structure.md) §6.2 | 19 | not started; it owns YEV-LEX-08, so every reserved word is either implemented or freed and the list is fixed |
| 21 | A release anyone can install | [26](docs/spec/26-governance-and-versioning.md), [25](docs/spec/25-platform-targets-and-packaging.md) | 13 | not started; no phase owns this and it is the difference between a project and a language other people can use. Done means a versioned toolchain a person can download and run without building it: an archive per platform the target matrix supports, the compiler binary inside it, a checksum published beside it, the version the archive answers to `yev --version`, and a stated support boundary - which platforms, which target, what the archive does not include. It is not Phase 15's: that phase owns the target matrix and the packaging formats, and this one owns a download a stranger can use |

The phases are ordered by dependency, not by ambition. Each one produces something
that runs and is tested; none of them is a rewrite of the previous one.

A phase's head is named in its State cell where the review or the evidence file recorded one:
phase 8 at `73f0e98`, phase 9 at `9aa2fdd`, phase 9B at `564bca8`, phase 11 at `9e5bb3c`. The
phases before them are
recorded by their verdicts in `docs/reviews/`, which name the commit they ran at where they could;
none of them records the commit the phase finished at, so no cell names one it cannot support.

## A phase, and a stage inside it

Two words, and this file uses them for two sizes of work. A **phase** is a row of the table
above. A **stage** is a unit of work inside a phase: stage 16 is the interface framework's own
sequence of items, and `docs/bootstrap/stage-13.md` is the account of item (4) of phase 13.

Every State cell above states the **phase's** status and nothing else. Where a stage inside a
phase closed and was reviewed, the cell names it as a sub-item with its review and the commit
the review ran at - "stage 16 closed and was reviewed at `0cc2fc3` in
`docs/reviews/phase-16-3.md`" - and never as the phase's status. A document whose title says
"close" says which thing closed: `docs/reviews/phase-16-3.md` opens "This is the close of
stage 16" and closes a stage, not phase 16, and `docs/bootstrap/stage-13.md` is titled for
item (4)'s close because items (5) to (7) of phase 13 are unbuilt.

That distinction is what made this file lie once. "The close of stage 16" was read as "phase
16 is finished", and a row was written from the reading rather than from the tree. A reader
who wants a phase's state reads its row; a reader who wants to know whether a stage closed
reads the review the cell names.

---

## Phase 0 — Foundation (done)

**Goal.** A repository, a specification of principles, a roadmap, and a bootstrap
compiler that really runs programs, with tests and continuous integration that prove
it.

**Delivered.** The repository layout; `README.md`, `README.ar.md`, `SPEC.md`,
`ROADMAP.md`, `docs/grammar.md`, `docs/architecture.md`, `docs/bootstrap.md`; a Rust
compiler with a lexer, a parser, an AST, a resolver, a tree-walking interpreter and
the `yev` command line with `run` and `check`; the Phase 0 subset (int, float, string,
bool and null; variables; arithmetic, comparison and logical operators; `if`/`else`
and `while`; functions with parameters, return values and recursion; `print`;
comments; checked integer arithmetic; diagnostics with file, line, column and a
caret); six example programs each with its expected output, executed by the suite;
and continuous integration that formats, lints, builds, tests and runs the examples.

**Acceptance, and its state.** `cargo test` passes locally and continuous integration
is green on GitHub. Both held at the start of Phase 1: 112 tests, and the run on
commit `51bd745`.

---

## Phase 1 — Specification baseline and the conformance harness

**Goal.** Make the specification binding and testable. The language's lexical surface
is frozen, the version policy is real, and every rule in the frozen surface has a test
that fails when the rule is broken. No feature work happens in this phase.

**Specification implemented.** Part [06](docs/spec/06-lexical-structure.md) in full,
part [26](docs/spec/26-governance-and-versioning.md) §26.1, §26.2 (the compiler
declares which channel it is) and §26.5, and the reporting requirements of part
[23](docs/spec/23-testing-debugging-and-performance.md) §23.1. The channels
themselves, as a release process rather than a declaration, are Phase 13's work.

**Work.**

1. **The conformance suite.** A directory of `.yev` programs with, for each one, the
   expected outcome: standard output, the exit code, and for failures the exact
   diagnostic phase, line, column and message. A test runner executes every case and
   reports the ones that disagree. The suite is the contract that a second
   implementation would be checked against, so it holds both positive programs (this
   must compile and print this) and negative programs (this must be rejected, here,
   with this message).
2. **The lexical surface.** Bring the lexer to part 06: binary, octal and hexadecimal
   literals with digit separators and type suffixes; `///` and `/** */` documentation
   comments; multi-line text and the escape set; the frozen keyword list, which means
   reserving the words in §6.2 that are not yet implemented so that a program cannot
   use them as identifiers and break when the feature arrives.
3. **Diagnostics as data.** Every diagnostic gets a stable code, so the conformance
   suite can assert on the code as well as the message, and so documentation can link
   to it (part [22](docs/spec/22-tooling.md) §22.3, YEV-TOOL-03).
4. **The version policy.** `yev --version` reports four separate identities: the
   language version, the compiler version, the language edition the compiler
   implements, and the release channel the build belongs to. A `VERSION` policy document states what a version number promises
   (part [26](docs/spec/26-governance-and-versioning.md) YEV-GOV-01, YEV-GOV-02).
5. **The decision record.** The open questions that block the lexical freeze are
   answered in `docs/spec/OPEN-QUESTIONS.md` and written into part 06: Q-05 (Unicode
   normalization and confusables) and Q-12 (the keyword language). Until the author
   answers them, the phase implements the conservative reading — no normalization, no
   confusable error, English keywords — and the tests record that reading so changing
   it later is a visible, tested change.

**Acceptance.**

- The conformance suite exists, runs under `cargo test`, and every case in it passes.
- Every rule in part 06 §6.1 to §6.3 has at least one positive and one negative case
  in the suite, and a test fails if a rule has none. The mapping from requirement to
  case is a table in `docs/spec/conformance/README.md`.
- The reserved-word list is enforced: a program using a reserved word as an
  identifier is rejected with the documented diagnostic.
- `yev --version` prints the language version, the compiler version and the edition,
  and a test asserts the exact output.
- Continuous integration runs the conformance suite as its own step, so a red suite
  is visible as a red suite and not as a generic test failure.

**State.** Implemented, and resubmitted after review. The conformance harness and its
cases; stable diagnostic codes with a document that a test keeps in step; the version
report with its four identities and the policy in [`docs/VERSION.md`](docs/VERSION.md);
`let` immutable, `var` mutable and a parameter bound once (`YEV3010`, `YEV3011`);
`const` bound to a literal (`YEV3012`, `YEV3013`); the reserved word list of part 06
§6.2 enforced (`YEV1010`) and held against the specification by
`compiler/tests/reserved_words.rs`; binary, octal and hexadecimal literals with digit
separators (`YEV1011`–`YEV1014`); `#Type` literal suffixes with the type's range
checked at both ends by the checker (`YEV3015`), the other literal diagnostics
(`YEV1016`–`YEV1019`, `YEV1021`–`YEV1023`) and the 64-bit range enforced (`YEV3014`); multi-line text; documentation
comments; and the requirement-to-case table in
[`docs/spec/conformance/README.md`](docs/spec/conformance/README.md), which gives every
rule of part 06 §6.1–§6.3 a positive and a negative check and is enforced by
`compiler/tests/conformance_map.rs`. Two things this phase does not do, both stated in
part 06: controlled interpolation is not implemented, and the Q-05 normalization
decision is the author's and still open.

**Why this phase came next.** Three reasons, in order of weight. The specification now
exists and nothing in the repository tests it: until a rule has a test, the rule is a
document, and a document cannot fail. The bootstrap compiler contradicts the
specification in named places (`let` mutability, `null` as a type, the keyword set,
the literal forms), and those contradictions must be visible and pinned before any
phase builds on top of them, or every later phase inherits an unstated meaning. And
every later phase's acceptance tests cite specification sections, which only works if
the sections are frozen and the harness that checks them already exists.

---

## Phase 2 — The type system core

**Goal.** Values have static types, checked before the program runs.

**Specification implemented.** Part [07](docs/spec/07-types-and-values.md) §7.1,
§7.3, §7.6; part [06](docs/spec/06-lexical-structure.md) §6.3 (`let`, `var`,
`const`); part [12](docs/spec/12-errors-and-contracts.md) §12.2 for `Option` and
`Result` as the first sum types; the non-negotiable rules YEV-PRIN-01 and YEV-TYPE-03
to YEV-TYPE-05.

**Work.** The primitive types with their fixed widths; type annotations and
inference; `let`, `var` and `const` with their specified mutability; `?T` and
`Option<T>`; `Result<T, E>`; explicit numeric conversion and `tryConvert`; the type
error diagnostics that name the expected type and the type found; and the migration of
the six examples to the specified `let`/`var` rules.

**Acceptance.** Every example is type-checked before it runs. A program with a type
error is rejected with a diagnostic that names the expected type and the type found,
and the conformance suite holds a negative case for each diagnostic. No implicit
text-to-number conversion exists, and a test proves it. Q-01 is closed and its rule
is already enforced (`YEV3010`, `YEV3011`); Q-03, the meaning of `null`, is settled by
this phase's type system and recorded in part 07 §7.8 and part 12 §12.7.

**State.** Implemented. The compiler type-checks a program before it runs, in
`compiler/src/checker.rs`, with the types in `compiler/src/types.rs`. What it holds:
`Bool`, `String`, `Unit`, the ten integer types of part 07 §7.1 with their fixed
widths, `Float16`, `Float32` and `Float64`, `?T` (written `Option<T>` in a type) and
`Result<T, E>`; a type on a declaration, on a parameter and on a result; inference from
the initializer and the context, with `Int64` the type of a whole number the context
does not type and `Float64` the type of a number with a fractional part; `some`,
`none`, `ok` and `err`; the fallback `??`; the narrowing `if (x != none)` performs; and
the two conversions of part 07 §7.6, `as` and `as?`. A type error names both types
(`YEV3016`), and each diagnostic this phase adds has a conformance case that provokes
it. The interpreter holds every whole number in 128 bits, and it enforces a narrower
type's range while the program runs (`YEV4017`), so the width is real and not a comment.

The migration the phase names is done: the six examples state their parameter and
result types, and the two that mixed types (`fizzbuzz`, `temperature`) now say what
they mean. The limits of part 06 §6.1 lifted from 64 bits to 128: `UInt64`'s highest
value and `Int128`'s highest are writable, `YEV3014` is retired, and the two bounds
that remain unwritable are `Int128`'s lowest and `UInt128`'s highest, both refused by
the lexer's 128-bit magnitude rule (`YEV1021`).

Not built in this phase, and recorded in part 07 §7.8: `Decimal` (refused with
`YEV3026`), `Char`, `StringView`, `Byte`, `Bytes`, `Buffer`, the composite types of
§7.2, generics, sum types with `match`, and the advanced type engine of §7.7. Q-03 is
closed: there is no `null`, absence is `none`, and part 07 §7.3, part 12 §12.7 and
`docs/spec/OPEN-QUESTIONS.md` record it.

**Depends on.** Phase 1.

---

## Phase 3 — Data types and pattern matching

**Goal.** Programs have data.

**Specification implemented.** Part [07](docs/spec/07-types-and-values.md) §7.2 and
§7.5; part [09](docs/spec/09-object-model.md) §9.1 for `struct`, `record` and `enum`;
part [10](docs/spec/10-control-flow-and-patterns.md) §10.2 and §10.3.

**Work.** `List<T>` and `Range`; `struct`, `record` and `enum` with data-carrying
cases; `match` and `when` with exhaustiveness checking, guards and destructuring;
`for`, `break`, `continue` and `loop`.

**Acceptance.** A program that matches an `enum` without covering every case is
rejected, with the missing case named. Unreachable branches are rejected and
duplicate patterns warn. Iteration over a list and over a range works, and a range is
proven not to become a list: a loop leaves a range of a hundred million numbers after
three turns.

**State.** Implemented. `List<T>` and `Range` are the two composite types of §7.2 this
phase builds, and `struct`, `record` and `enum` the three declaration forms of part 09
§9.1. A match arm covers a case only when its guard cannot fail, so a guarded arm
covers nothing; an arm a wildcard or an earlier unguarded arm has already covered is
rejected (`YEV3036`), and a guarded arm followed by an unguarded one for the same case
warns (`YEV3047`). A builtin's name cannot name a function, a type or a case
(`YEV3043`). Each diagnostic this phase adds has a conformance case or a test, and the
requirement-to-case table in
[`docs/spec/conformance/README.md`](docs/spec/conformance/README.md) now covers part
10 §10.2 and §10.3 as well as part 07.

Not built in this phase, and moved by it: the other composite types of §7.2, which are
`Tuple`, `Array<T, N>`, `Vector<T>`, `Map<K, V>`, `Set<T>`, `Slice<T>`, `Span<T>` and
function types; the `Iterable` and `Iterator` protocols of YEV-FLOW-04 and the
generators and transformation chains of YEV-FLOW-05; and `sealed`, which §7.5 names
beside `enum`. A map, a set and a protocol all rest on equality, hashing and traits,
which is Phase 4's work, so they are Phase 4's now rather than this phase's; the
recorded gaps are in part 07 §7.8, part 09 §9.1 and part 10 §10.4.

**Depends on.** Phase 2.

---

## Phase 4 — Functions in full: generics, traits and closures

**Goal.** The function surface the specification defines.

**Specification implemented.** Part [08](docs/spec/08-functions-and-expressions.md) in
full; part [09](docs/spec/09-object-model.md) §9.1 for `interface`, `trait`,
`extension` and `sealed`, and §9.2 and §9.3; part [07](docs/spec/07-types-and-values.md)
§7.2 for the composite types Phase 3 did not build, §7.4, and §7.5 for `sealed`.

**Work, opening with what Phase 3 deferred.** First, the composite types of part 07
§7.2 that Phase 3 did not build and could not: tuples, fixed arrays `Array<T, N>`,
`Vector<T>`, `Map<K, V>`, `Set<T>`, `Slice<T>`, `Span<T>` and function types, and
`sealed` from §7.5. They come first because a map and a set rest on equality and
hashing and on the traits this phase builds, and a slice rests on the borrows Phase 5
builds. Second, the `Iterable` and `Iterator` protocols of part 10 YEV-FLOW-04 and the
generators and transformation chains of YEV-FLOW-05, which are traits applied to those
collections.

Then the function surface: function values, closures and lambdas; named, default and
variadic parameters; overloading with ambiguity rejection; generic functions and types
with `where` constraints; `interface` and `trait` with default implementations;
extension functions; operator overloading under YEV-FN-04; generator functions with
`yield`; `guard` and `defer`; the purity marker and the optimisation hints with their
meaning-preserving tests.

**Acceptance.** A generic function with a constraint compiles and rejects a type that
does not satisfy it, with the constraint named. An overload set that is ambiguous is
rejected. A program with `inline` and the same program without it produce identical
output. A closure captures a value under the ownership rule and the test proves the
rule is enforced.

**State.** Complete. Landed: part 07 §7.9, which states what equality,
ordering and hashing mean for every type before the containers rest on them
(YEV-TYPE-13 to YEV-TYPE-15); `Tuple` in the language and in the type system, with
`.0` reads; `Array<T, N>` with a length the compiler knows, a bracket literal typed by
its context, a length that has to match, and position reads checked when the program
is compiled (`YEV3049`); `Vector<T>` as the second spelling of `List<T>`; `value[i]` over a list, a vector and
an array, with a computed position checked when the program runs (`YEV4026`); and
`Map<K, V>` and `Set<T>`, built on a hash that agrees with equality, with `get`,
`has`, `keys`, `values`, `len`, a `for` loop over a set, and the key rule of
YEV-TYPE-15 enforced before the program runs (`YEV3054`); function types,
`(A, B) -> R`, with a function named by the program as their value, so a function is
stored, passed, returned and called through the value that holds it, wherever that
value is held; and `extension` with inherent methods, so a type declares the methods a
value of it answers to, resolved against the type of the value the dot is written on
(`YEV3060` to `YEV3064`). `trait` with explicit implementation and the
resolution rules of part 09 §9.1 YEV-OBJ-09 to YEV-OBJ-13; and the copy of a range,
`subsequence`, which is a copy and not a view (part 07 §7.2). The `Iterable<T>` protocol of part 10
YEV-FLOW-04 is built: a trait with a type parameter, implemented by a declared type or
by the collections the language builds, granted by a `where` clause, with `for (item in
value)` walking any type that implements it. `Iterator<T>`, and with it the generator
chains of YEV-FLOW-05, are Phase 5's: a cursor has to advance a receiver a method can
change, which is a borrow, and a chain that answers a collection needs either that cursor
or a collection that grows, and no builtin appends to a list (part 10 §10.4 states it).
Also built: generic functions with `where` clauses discharged at the call site through a
dictionary (part 07 §7.4 YEV-TYPE-18), generic traits and the `Iterable<T>` protocol with
`for (item in value)` walking any type that implements it, `push` with an eager `map` a
program writes for itself (part 07 §7.2, part 10 §10.4), anonymous functions that capture
a copy (part 08 §8.5), lowered where they are written into a function of the module whose parameters
are the copies it took followed by its own, with a `closure` value carrying them (part 16 §16.2),
overloading told apart by how many arguments a call passes
(`YEV3090`, `YEV3091`), `guard` and `defer` (part 10 §10.1), and the optimisation hints,
accepted and held to their promise by a test that the output does not change (part 08
§8.4). What remains of the function surface is deferred by name rather than left unsaid: named,
default and variadic parameters, operator overloading, generator functions with `yield`,
the purity marker, and the rest of the type engine's §7.7, which need either the module
system, the standard library of part 20 or the borrows of Phase 5. `Slice<T>` and `Span<T>` are
Phase 5's: they are views with lifetimes, and a type whose meaning changes when borrow
checking arrives must not be built first. `sealed` (YEV-OBJ-14) has moved out of this
phase to the one that brings modules: a single-file compiler has no case that tells a
sealed trait from an unsealed one, so the compiler refuses `sealed` with a diagnostic
that says it needs the module system rather than accept a keyword that changes
nothing.

**Depends on.** Phase 3.

---

## Phase 5 — Memory and ownership

**Goal.** The ownership model is enforced by the compiler.

**Specification implemented.** Part [11](docs/spec/11-memory-and-ownership.md) §11.5,
which is the honest record of what this build enforces: part 11 in full describes a
language with references that carry lifetimes, and this phase builds the part of it
that a copy-semantics bootstrap can carry.

**Work.** Move and copy semantics with `Copyable`; shared and exclusive borrows; the
borrow checker; lifetime inference with annotations only where inference fails;
RAII for files and handles; the `unsafe` block with its mandatory written
justification (YEV-MEM-09); the leak, use-after-release and uninitialised-access
analysis.

**Acceptance.** A program that uses a value after moving it is rejected, and the
diagnostic names the move. A program with two simultaneous exclusive borrows is
rejected. Every `unsafe` block in the repository's own sources has a justification
that a test checks exists. A resource released by RAII is proven released by a test
that counts open handles.

**State.** Complete for the subset part 11 §11.5 records. Landed: `File` as the first
type that is not `Copyable`, with RAII release that flushes and a test that counts the
handles a run leaves open; the move rule with a diagnostic naming the new owner
(`YEV3099`), a dead name keyed by its binding rather than its spelling, and a move into
a loop body refused (`YEV3100`); borrows as call arguments with the one lifetime this
bootstrap has — `&h` and `&mut h`, a borrow written on a parameter and nowhere else
(`YEV3102`), one exclusive borrow of a handle and no other borrow of it (`YEV3103`),
shared borrows beside each other; and `unsafe` reserved but unused, with the
justification rule held over the compiler's own Rust by
`compiler/tests/unsafe_justification.rs`.

What moved, and why: a reference with a named lifetime, a borrow that outlives its
call, a resource in a parameter, a return, a container or a capture, and a container
that owns its elements all need a second lifetime or an owning container, and none can
be built on copies. Part 11 §11.5 names each where it refuses it. The borrow checker
here is the call-shaped part of it, not the whole one, and the leak, use-after-release
and uninitialised-access analysis are the run-time refusals (`YEV4038`) and the
compiler's own checks, not a static analysis pass.

**Depends on.** Phase 4.

---

## Phase 6 — Errors and contracts

**Goal.** Failure is part of the type system, and contracts are checked.

**Specification implemented.** Part [12](docs/spec/12-errors-and-contracts.md) §12.8,
which is the honest record: `throws` waits for Q-02, so the part cannot be implemented in
full by a phase that runs before that question is answered.

**Work.** `Result` and `Option` ergonomics (the operators that propagate and unwrap
safely); `throws` with declared effects and `try`/`catch`; preconditions,
postconditions and invariants; `assert` and `check` with their restriction on
untrusted input; `panic` with a diagnostic report; the limited verification engine
with its honest report of what it could not prove (YEV-ERR-06).

**Acceptance.** A `?T` used as a `T` without a check is rejected. A contract that a test
violates fails at the documented point, with the documented message. A panic reports
where the run stopped and the calls that led there. An error a `?` finds is returned from
the function, and a function that does not return a `Result` cannot use one.

What the phase does not claim: there is no linter rule for YEV-ERR-05, because no
compiler can see where a value came from, and part 12 §12.8 says so; a function that
throws without declaring it cannot be rejected while nothing throws.

**State.** Complete for the subset part 12 §12.8 records. Landed: `panic` and `assert`
with a report naming the position and every call in progress, and both counted as leaving
a function by the return analysis; `?` on a `Result`, which returns the error at once
(`YEV3105`, `YEV3106`, `YEV3107`); `requires` and `ensures`, checked when the function is
called and when it returns, reported as a panic naming the clause (`YEV4047`, `YEV4048`),
with `result` standing for the returned value (`YEV3108`); and the statement that a
`while` whose condition is constant is not analysed, so `loop` is the form for a loop that
cannot fall through.

What moved, and why: `throws`, `try` and `catch` wait for Q-02, which the source
documents both decide and leave open; invariants wait for a type with a lifetime;
`check`, the verification engine's static proofs and its report of what it could not
prove wait for the type engine's later phases. Part 12 §12.8 names each.

**Depends on.** Phase 5.

---

## Phase 7 — Modules, packages and the build system

**Goal.** Programs made of more than one file, and a way to share them.

**Specification implemented.** Part [05](docs/spec/05-projects-modules-and-imports.md)
§5.6, which is the honest record: the bootstrap builds one project of modules, and the
rest of part 05 waits for the phases that bring packages, a lock file and a registry.

**Work.** Modules with `pub`, `internal`, `protected` and `private`; the import forms
of §5.4 including aliases, re-export and platform-conditional imports; `yev.toml` and
`yev.lock`; the dependency resolver with cycle rejection (YEV-FILE-07); the commands
`yev new`, `yev init`, `yev build`, `yev add`, `yev remove`, `yev update`, `yev lock`,
`yev check`, `yev clean`; offline builds from a local package store; signing and SBOM
generation for a published package.

**Acceptance.** A project of three modules in two packages builds, and a cycle between
the packages is rejected with both packages named. A build with no network connection
succeeds from the lock file, and the produced artefact is byte-identical to the
networked build where the specification allows it. `yev add` followed by `yev build`
works on a clean machine. A name conflict on import is reported, and the alias fixes
it.

**State.** Accepted. Landed: `yev.toml` read for `name` and `entry` with every other
key refused, the entry checked before anything is built from it, and a key written twice
refused rather than the later line winning (`YEV2015` to `YEV2032`); the name-to-file
mapping, one-to-one by construction, with a name that is not a chain of identifiers
refused and a file whose own name holds a dot not a module at all; the module graph, with
an import of a module the project does not hold refused (`YEV2033`) and a cycle refused
with the chain named (`YEV2034`), in an order the names decide rather than the layout on
disk; symbolic links refused rather than followed, in the source tree and for the entry
(`YEV2035`); `pub` on a declaration; and `yev run <dir>` and `yev check <dir>`, which read
the manifest, read every module, and run the entry module's statements with every
module's declarations in scope, with a diagnostic in a module naming that module's own
file and line. The rest of part 05 — packages, a lock file, a registry — is not built and
waits for the phase that brings it. The review rounds closed: enums and extensions
regressed by the cross-module rewrite, an imported case used as a pattern matching
everything, internal `::` names reaching a message, a `pub fn` naming a private type
refused at its own module, a private extension reachable project-wide and written as not
claimed in §5.6, and a project's own module silently replaced by a library module of the
same name, which part 20 §20.18 now decides the other way: the project's module wins, and
the library fills a name the project lacks.

Landed after that: resolution through an `import` in its three forms, each module's
declarations given a name of their own, `pub` enforced so another module reaches only what
says `pub` (`YEV3122`), a method of a private extension refused from another module
(`YEV3126`), a `pub` signature that names a type which does not say `pub` refused at the
declaration (`YEV3127`), and `sealed` a keyword that refuses an implementation outside the
module that declares the trait (`YEV3123`, YEV-OBJ-14).

What this phase does not claim yet: a private extension that implements a `pub` trait stays
private (that call resolves as a trait method, and that path does not know which module
wrote the extension), aliases as bindings, re-export, platform-conditional imports,
`yev.lock`, the package commands
(`yev new`, `yev build`, `yev add`, `yev update`, `yev lock`, `yev clean`), a package
registry, signing, and SBOM generation. Each is a promise a command in this repository
would have to prove, and none of them has one.

**Depends on.** Phase 6.

---

## Phase 8 — The standard library core

**Goal.** The libraries every program needs, written in YEV wherever YEV can express
them.

**Specification implemented.** Part [20](docs/spec/20-standard-library.md) §20.18, which
is the honest record: the build carries a standard library as YEV modules, and the rest of
part 20 is a proposal whose signatures the source itself calls preliminary.

**Work.** `yev.core`, `yev.text`, `yev.collections`, `yev.math`, `yev.time`, `yev.io`,
`yev.net`, `yev.json` and `yev.data`, `yev.crypto` and `yev.security`,
`yev.concurrent` primitives, `yev.storage` and `yev.db` interfaces. Each function
documents its effect, its errors, its cost and its permissions (YEV-STD-01).

**Acceptance.** Every function in those packages exists, is documented, and has tests
including its error paths. The compiler's own front end uses the library rather than
private helpers for text and collections, and a test asserts the dependency. TLS is on
by default and a test proves certificate verification cannot be disabled in a
production profile.

**State.** Accepted at `73f0e98`, and the verdict is `docs/reviews/phase-8.md`. Landed: `yev.core` (`identity`, and the traits `Eq` and `Ord` with
an extension for each type the language already compares or orders), `yev.collections`
(`count`, `contains`, `first`, `last`, `appended`, `sum`, `distinct`, `sorted`, `flatMap`,
`zip`, `chunked`, `reduce`, and the generic `map`, `filter`, `any`, `all`, `fold`, which take
a function value), `yev.math` (`absInt`, `absFloat`, `minInt`, `maxInt`, `clampInt`,
`signInt`) and `yev.text` (`length`, `contains`, `startsWith`, `endsWith`, `trim`, `split`,
`join`, `replace`), each
written in YEV on what the language already has, with a project test per module; and the
three text builtins those functions are written on, `text_length`, `text_slice` and
`text_byte`, with their refusals. Not built: the rest of part 20 §20.1–§20.11, which the
acceptance above still asks for; and `binarySearch` and `groupBy`, which need a list whose
order the type records or a `Map` keyed by a type parameter, and `parseInt`, `parseFloat` and
the rounding functions, which need a way to read a `Result` or a conversion from a float to a
whole number.

**Depends on.** Phase 7.

---

## Phase 9 — Concurrency

**Goal.** Structured concurrency in the language.

**Specification implemented.** Part [13](docs/spec/13-concurrency.md) in full, and
part [20](docs/spec/20-standard-library.md) §20.10.

**Work.** `await` with declared suspension points; `Task` and `TaskGroup`; `Sendable`
checking; cooperative cancellation with checkpoints; the task-tree diagnostics;
`async`, `Actor`, `Channel` and `Stream`, which phase 9B owns because each of them is a
wait that starts inside a call or a loop.

**Acceptance.** A task created outside a parent scope is rejected. A type that is not
`Sendable` crossing a task boundary is rejected. A cancelled task group leaves no
running child, proven by a test that counts live tasks. A race-detection run over the
concurrency suite reports nothing. In a one-thread build a race detector has nothing to
detect, so the last item means what it can mean here: every case program that runs
prints the same output on a second run, which is a property of the queue and not of a
detector (part 13 §13.4.9).

**State.** Accepted at `9aa2fdd`, and the verdict is `docs/reviews/phase-9.md`. Part 13 §13.4 states the
subset, and what it builds is: the queue,
`spawn<T>(f: () -> T) -> Task<T>` with `join` answering the value the body returned; `cancel`,
which skips a task that has not started, and `YEV4064` when a cancelled task is joined;
statement-level `await`, which suspends a task body and lets the queue carry on, with its
refusals for a bigger statement (`YEV4061`), a called function (`YEV4062`, retired by phase 9B),
a `defer` block (`YEV4063`) and the program's own statements (`YEV4058`); a cancel checkpoint, so a running
task stops between its statements and a stopped task answers nothing (`YEV4064`); the diagnostic
for a queue whose tasks wait for one another (`YEV4060`); a failure inside a task naming that
task and its parent; and the boundary rule, which keeps a `File` from crossing into or out of a
task (`YEV3096`, `YEV3095`, `YEV4066`, and the payload of an `Option` or a `Result`); a group of
tasks, which `spawn_in` adds a member to, `join_group` drains, `cancel_group` stops and
`group_live` counts, with the group refused where it would leave the scope that owns it
(`YEV3137`, `YEV4068`); and a parent that does not finish before the tasks it spawned, so a
task's scope is the interval from its `spawn` to its children's end and there are no orphan tasks
(part 13 §13.4.8). Not built: `async` and `actor`, which are still reserved words with no meaning
(`YEV1010`), `task`, `Channel` and `Stream`, which phase 9B owns: they wait for a task state
that holds a call's frames and a loop's position, so a task can suspend inside a call and inside
an iteration (part 13 §13.4.9). Of the four acceptance items the second is met as a rule over two
types rather than as a trait: a `File` and a `TaskGroup` are the two things that do not cross, and
part 13 §13.4.4 says why the rule is written as what cannot cross. The fourth is met by the sweep
that runs every case program that prints twice and compares the two outputs. The first is met by
the parent rule: every task is spawned by a task or by the program, and the spawning task's scope does
not end before the child's (part 13 §13.4.8). The third is about a group's direct members,
because cancelling a group is not transitive.

**Depends on.** Phase 8.

---

## Phase 9B — The resumable interpreter and the waits built on it

**Goal.** A task that can suspend inside a call and inside a loop, and the four constructs
that need it.

**Specification implemented.** Part [13](docs/spec/13-concurrency.md) §13.3, §13.1's
`Actor`, `Channel` and `Stream` rows, and part [20](docs/spec/20-standard-library.md)
§20.10.

**Work.** A task state that holds a call's frames and a loop's position, so a task suspends
where a call waits and where an iteration turns rather than only between the statements of its
body; on that, `async` on a signature, `Actor` with its mailbox, `Channel` with a bounded
capacity and a close, `Stream`, and `sleep` and `withTimeout`. The shape the evaluator takes is
stated before any of it is built, in part 13 §13.5: a frame stack the interpreter owns, one frame
per call that may suspend, the loops each frame is inside, and a wait written as a whole
statement of the frame it appears in.

**Acceptance.** A function declared `async` is called from a task body and the task suspends
inside the call, proven by another task running while it waits. Two tasks exchange a value
through a `Channel` and neither reads the other's turn out of order. An `Actor` answers a
message sent to it from two tasks and its state changes once per message. `sleep` suspends the
task and not the queue.

**State.** Finished. What it built is: a task's state as a stack of frames, so a call to a
function that may suspend pushes one and the task suspends and resumes inside a call (§13.5.1); a
wait written as a statement of a frame, refused in a bigger expression (`YEV3140`), inside a
bigger statement (`YEV4074`) and in a `defer` block (`YEV4063`); `async` as a keyword on a
declaration and the property travelling with the value (`YEV3141`); a loop at the top level of a
frame's body keeping its position, one level down for a loop in a loop body (§13.5.3); `sleep` on
the clock the queue keeps (§13.5.6); `Channel<T>` with a capacity, a close, and `send` and
`receive` as waits that come back to their own statement (§13.5.7); an actor as the shape the
task and the channel make, its state a name in the body's scope, the word `actor` still reserved
with no meaning of its own (§13.5.8); `Stream<T>` as the receive-only view of a channel (§13.5.9);
and `with_timeout`, which runs an operation as a task of its own, answers its result or `none` at
the deadline, and stops the operation and every task it started (§13.5.10). Every wait in this
part is one thing: a wait that starts inside something a task's state holds.

The four acceptance items of Phase 9 are met, and each is checked by a command in
`docs/reviews/phase-9-evidence.md`: a task is not created outside a parent scope, because every
task is spawned by a task or by the program and the spawning scope does not end before the
child's; a value that is not `Sendable` does not cross a task boundary, which is the boundary rule
over a `File` and a `TaskGroup`; a cancelled group leaves no live member, counted by a test; and a
race detector over a one-thread build means what it can mean here, so every case program that
prints produces the same output twice.

**Depends on.** Phase 9.

---

## Phase 10 — Metaprogramming and reflection

**Goal.** Attributes, macros, reflection and generation.

**Specification implemented.** Part [14](docs/spec/14-metaprogramming-and-reflection.md)
in full, with Q-13 deciding the macro scope.

**Work.** Annotations with compile-time verification; hygienic macros with time and
memory limits and no network or file access without a declared permission; `derive`
for comparison, serialisation and documentation; reflection that can be reduced or
disabled in a release build.

**Acceptance.** A macro cannot read a file or open a socket during compilation, proven
by a test that tries. A generated `derive` output is reproducible: two builds produce
identical generated source. Reflection disabled in a release build produces a smaller
artefact, and a test measures it.

**State.** Finished. Attributes are built: the closed registry (`YEV3150`), the placement rule
(`YEV2048`) at every place an attribute can stand without a declaration that reads it, and
`@deprecated` refused at every use of the name, once per declaration (`YEV3151`, `YEV3152`,
`YEV3153`). `@derive(Eq)` is built: `equal` is generated as an extension of the type, `yev derive
<file>` prints that source, and `compiler/tests/derive.rs` compares two builds of one file byte for
byte. `@reflect` is built: `yev metadata <file>` prints the description of the types that write it
and nothing for a program that asks for none, and `compiler/tests/reflection.rs` compares two builds
byte for byte. Macros are built: a template expanded before the program is checked, with the
arguments inserted as trees, a body that may not carry a handle, a wait or the clock, a depth and a
count that stop an expansion with no end, and one rule refusing any attribute written twice
(`compiler/tests/macros.rs`). The phase's three acceptance items each have a row in
`docs/reviews/phase-9-evidence.md`, and the artefact measurement is Phase 11's, as §14.6 records.

**Depends on.** Phase 9.

---

## Phase 11 — YIR and the first native back end

**Goal.** A real intermediate representation and machine code, instead of walking the
tree.

**Specification implemented.** Part [16](docs/spec/16-compiler-and-ir.md) in full, and
part [31](docs/spec/31-independence-and-native-toolchain.md) §31.2.

**Work.** The YIR definition and its validator; lowering from the typed and verified
HIR; the optimisation passes of §16.3 with their correctness tests; a native back end
for one architecture (x86-64 as the development host, ARM64 where a device is
available), with target description, instruction selection, legalisation, register
allocation, frame construction, scheduling, encoding, relocations, unwind tables and
debug information; the build profiles of §16.4.

**Acceptance.** Every example and every conformance case produces the same output when
compiled natively as when interpreted, for both profiles. The YIR validator rejects a
hand-built invalid module with a diagnostic naming the violated rule. An optimised and
an unoptimised build of the same program produce identical output across the whole
suite, which is the test that YEV-CMP-05 demands. The compiler produces object files,
and a test links and runs them.

**State.** Done. The phase closed at `9e5bb3c`. The YIR definition, its validator
and the evaluator that runs a module are in place, and the lowering reaches the subset part 16 §16.2
lists, construct by construct, with a test that the interpreter and the module answer the same thing
for each. Four optimisation passes are in `compiler/src/optimise.rs`: constant folding, constant
propagation, dead code elimination and inlining to a fixed point, each held to the rules §16.3 states
and checked by `compiler/tests/optimisation.rs`, which runs every corpus program that reaches a module
with the passes on and with them off and compares both answers.

`yev build` writes an x86-64 executable for `x86_64-unknown-linux-gnu`, the target part 31
§31.2 fixes, out of `compiler/src/native.rs`: `Int64`, `Float64`, `Bool`, `Unit` and `String`,
the arithmetic and comparisons on both numbers, a conversion between them, `==` and `!=` on
two texts, calls, branches, `return`, and `print` of a number, a `Bool` or a text, with a
division by zero, an `Int64` that leaves its range and a call deeper than the language allows
stopping under the interpreter's codes and in its words. A text is a handle to bytes the
module owns, so nothing is allocated. What it does not compile yet it refuses by name with
`YEV5028` rather than emit something that runs and is wrong. The host's `as` and `ld` turn the
module into a file, and they are a stated stopgap: Phase 12 is where YEV's own assembler and
linker take that place, and nothing in the back end assumes they stay.

Since `f93a4f4` this is history rather than the state: `yev build` parses the YMA text, writes
the object with `elf::object_keeping_locals` and links it with `linker::link`, and
`compiler/src/main.rs` runs no host tool at all. The stopgap the paragraph above describes was
Phase 12's, and Phase 12 took it.

Measured on the corpus at this stage: of 564 conformance cases, 157 reach a module and 151 of those
are compiled; the other six are refused by name, and that is the arm's documented answer rather than
a gap. A loop whose end the back end cannot prove unreachable is refused instead of emitted, because
this back end does not count statements and a compiled loop that never leaves would run where the
interpreter stops at its ceiling (part 17 §17.4, `YEV5028`); `==` on a list, a struct, a tuple, an
enum and an optional is refused for the same kind of reason, since a comparison of one slot is not a
comparison of that value (part 07 §7.9, `YEV5028`). The two numbers are the ones
`compiler/tests/aarch64_correspondence.rs` pins, so a case that moves between compiled and refused
moves them there first. The `for` over a list among those 142 is not a piece of work of its own: it lowers to `len` and a position read, so it came free with
those two, and what is actually left of `for` is the walk over a map or a set, which is
waiting on the map and the set themselves.

Since that measurement the phase has closed four of its items, each as its own increment: the
conversion between `Int64` and `Float64` with the range of each checked against the type rather than
the machine; anonymous functions, which carry a copy of each name their body reads and of no other
name, with the arena measured to the byte (`32` bytes a closure, `262,144` of them to the 8 MiB edge,
part 16 §16.5); the build profiles, where `debug` lowers without the passes and `release` runs them and
is the default; and the object file, which a build now leaves beside the program and a test links with
`ld` on its own. The line table of part 31 §31.2 is the increment after them: a debug build writes
`.file` and `.loc`, a release build carries no debug information at all, and
`YEV5030` holds the module to one line per instruction.

The phase closes with a register allocator that keeps one register's worth of constants out of their
slots and with unwind information for every function and every runtime routine; what is left of the
allocator is its next increment rather than this phase's remainder - more registers, the callee-saved
ones with their save and restore, and a path that does not reserve a frame slot for a value it keeps
in a register. The rest of the subset stays construct by construct, and the three profiles of §16.4
that are not built stay refused by name: `debug` and `release` are, and `profile`, `sanitized` and
`reproducible` are refused until the instrumented runtime, the sanitizer and the toolchain
fingerprint exist.

**The order the rest of the module path is taken in**, so it is not relitigated: part 12's errors and
contracts first, then part 09's extensions and methods, then part 11's files and borrows, then part
13's tasks. Part 12 is a stop with a report, which YIR already carries as `trap` and the interpreter
already defines the sentence for; part 11 needs a resource model inside YIR and would touch every
value a module carries, which is the largest of the four; part 13 needs frames, which this build has
least of.

**Depends on.** Phase 10.

---

## Phase 12 — Assembler, linker, ABI and object formats

**Goal.** YEV owns its own binary toolchain for one target.

**Specification implemented.** Part [31](docs/spec/31-independence-and-native-toolchain.md)
§31.3 to §31.6.

**Work.** The YEV Assembler and YMA with architecture verification and a disassembler;
the YEV Linker with symbol resolution, relocation, link maps, strict verification and
incremental linking; the YEV ABI for the first target with its documented calling
convention, data layout, ownership boundary, symbol mangling and versioning; the
object format for that target.

**Acceptance.** The assembler rejects an instruction that is invalid for the target
and accepts the ones the back end emits, with a round-trip test: back end to assembly
to object file to executable, byte-comparable where the toolchain is deterministic.
The linker detects an ABI version mismatch between two object files and refuses to
produce the final file, naming both versions. A binary built with YEV's own linker
runs the full conformance suite. No external assembler or linker is required for the
supported target.

**Depends on.** Phase 11.

**State.** Started at `aa2c7f9`. Two increments are in the tree. The first is YMA, the
assembler's own text, specified in part 31 §31.3 with its five decisions: operands in the
order the architecture's manual writes them, an operand's class readable from its spelling,
one branch width and it is the near width, a label that is a name or a number, and an
instruction set that is exactly the set the back end emits. `compiler/src/yma.rs` parses that
text, and `compiler/src/yma_forms.rs` is its table: 115 forms over 68 mnemonics, each one a
shape the back end emitted on some program in the corpus. The length of an instruction is a
function of its operands and not a constant per mnemonic, measured over the 2,085 distinct
instruction lines the emitter produces on the corpus (`compiler/tests/yma-lengths.txt`,
regenerated by `tools/yma-lengths.sh`), with the shapes the corpus does not contain measured
against the host assembler while the test runs. The refusals are `YEV6001` to `YEV6006`.

The second increment is the encoder and the object file. The encoder turns a parsed line into bytes,
and it is the same function that answers the line's length, so the two cannot drift apart; its guard
encodes those same 1,451 lines and compares the whole run with the bytes the host assembler writes.
`compiler/src/elf.rs` writes an ELF64 relocatable object - the sections the back end emits, a symbol
table with a section symbol per section, one RELA section per section with the target's own relocation
types, the two string tables and `.eh_frame` - and the guards are the platform's own tools: `readelf`
decodes it, `ld` links it, the linked program runs, and the frames it describes are the frames the
host describes for the same text. `compiler/tests/round_trip.rs` takes the phase's acceptance sentence
as far as this increment can: all 142 cases the back end emits are lowered, emitted, translated to
YMA, assembled here, linked by the host's `ld`, run, and compared with the interpreter.

Built since this paragraph was written, and measured where it is used: the YEV Linker -
`compiler/src/linker.rs`, held by 24 tests in `compiler/tests/linker.rs`, reached by
`round_trip.rs` for every case the back end emits, and reached by `yev build` itself since
`f93a4f4` - and the line table in the object, `.debug_line`, written at `compiler/src/elf.rs`.

Not built, and named so the cell above cannot be read as more: the ABI document and the
disassembler. The round trip's translation of the emitter's spelling into YMA is still a
stopgap with an owner.

---

## Phase 13 — Self-hosting and the reproducible bootstrap

**Goal.** The compiler is a YEV program that builds itself. This phase owns self-hosting: the
compiler written in YEV, building itself, reaching a reproducible fixed point with Stage 0's
identity recorded. Phase 19 is the one after it, and it owns something else: taking the host
toolchain out of the path a YEV project needs.

**Specification implemented.** Part [31](docs/spec/31-independence-and-native-toolchain.md)
§31.8, Stage 1 to Stage 3.

**Work.** Port the compiler in the pipeline order: lexer, parser, resolver, type
checker, interpreter, then the command line, then the back end. Run both compilers
against the whole suite at every step. Then the self build, then the reproducible
bootstrap with the recorded Stage 0 identity.

**Acceptance.** Stage 1: the Rust compiler compiles the YEV compiler source. Stage 2:
the YEV compiler compiles itself, and the resulting compiler passes the full suite,
including identical diagnostics and exit codes. Stage 3: a rebuild in a clean
environment produces a fixed point — the compiler built by itself builds itself to an
identical result — and that check runs in continuous integration. The Stage 0 identity
is recorded in the build record.

**Depends on.** Phase 12.

**State.** In progress, and four of its seven steps have something built: (1) the subset the compiler
source may use, (2) the front end in YEV - the lexer, the parser and the resolver, each answering
Stage 0 over the corpus the pass answers, with the parser reading Stage 0's token form rather than
source text - and (4) the lowering and the back end are built, and (3) the checker in YEV is partly
built; (5) to (7), the fixed point, the conformance suite run by the Stage-2 binary and the clean
rebuild, are not. What the first two are in the tree: the subset is `docs/bootstrap/subset.md` with
the probe that holds it, and the lexer written in YEV is
`bootstrap/lexer/scan.yev`, held to Stage 0's tokens one token at a time over the corpus by
`docs/bootstrap/tokens.md`. `bootstrap/cost/lookup.yev` measures what a symbol table written as a
list of pairs costs, because the subset has no map; it is a measurement, not a stage.

Not built, and each is what the phase's acceptance needs: the checker in YEV answering the whole of
the form, which answers sixteen of the twenty-two codes today over the forty-three cases
`compiler/tests/bootstrap_checker.rs` names and says nothing over the rest; Stage 2, the fixed
point where the compiler built by itself builds itself to an identical result; the conformance
suite run by the Stage-2 binary; and Stage 3, the clean rebuild in a clean environment with
Stage 0's identity in the build record. The phase's acceptance is those stages and not a lexer,
so the phase is not done.

Built, and this paragraph said otherwise until the record was repaired: the lowering and the
back end in YEV. `docs/reviews/phase-13.md` is the review that landed it and
`docs/bootstrap/stage-13.md` is the account, and its number is that the walk lowering the
compiler's own source writes the same lines `yev lower` writes - 62 of 62, 0 diff lines,
measured on that chain's own tree.

It owns Stages 1 to 3 of part 31 §31.8 and nothing beyond them. Whether a machine without the host
toolchain can build YEV is Phase 19's acceptance, not this phase's.

It is finished after row 14, not before it: nothing row 14 builds closes any of the seven items
above, and no row 14 commit says this phase is closed.

---

## Phase 14 — Debugger, YDI and the developer tools

**Goal.** The tools a language is judged by.

**Specification implemented.** Part [22](docs/spec/22-tooling.md) §22.2 to §22.4, part
[23](docs/spec/23-testing-debugging-and-performance.md) §23.2 to §23.5, part
[31](docs/spec/31-independence-and-native-toolchain.md) §31.7.

**Work.** The YDI format and its emission; the YEV Debugger with breakpoints,
watchpoints, stepping, stack and variable inspection, ownership and resource display,
and task tracing; the formatter; the linter with severities; the language server with
completion, definition, references, rename and diagnostics; the documentation
generator; the test runner; the profiler.

**Acceptance.** A program is debugged end to end: a breakpoint stops it, a variable is
read, a task tree is displayed, and the run continues to completion. The formatter is
idempotent, and a test formats the whole repository and finds no change on the second
pass. The language server answers completion and definition for a multi-module
project. Every diagnostic has a stable code and a link target.

**Status.** Closed, and this paragraph is what the file says rather than what a message said. Every item of the Work list is built, and the phase's acceptance is met on the tree: a breakpoint stops a program, a variable is read, a task tree is displayed and the run continues to completion, from the interpreter and from the native binary; the formatter is idempotent and the whole repository formats to no change on a second pass; the language server answers completion and definition for a multi-module project, and its rename edits every reference the checker found; every diagnostic has a stable code and a link target. Row 14B carries the one limit a reader might otherwise assume away: breakpoints are chosen at build time, so nothing attaches to a running process.

**Depends on.** Phase 13.

---

## Phase 15 — Core, runtime and the target matrix

**Goal.** The runtime is a defined component, and more than one target is real.

**Specification implemented.** Part [17](docs/spec/17-core-and-runtime.md) in full;
part [25](docs/spec/25-platform-targets-and-packaging.md) for the non-mobile targets.

**Work.** The core with its ABI, allocation, panic and diagnostic interfaces; the
runtime with scheduling, heap management and cleanup; the environments of §17.3 (native
application, server, freestanding, WebAssembly, plugin); additional architectures
through the Target RFC process of §31.2; the Linux, Windows, macOS, server and web
targets as far as their toolchains allow.

**Acceptance.** A freestanding program builds with the reduced core and runs without
the runtime's scheduler. A server program builds and serves a request under the server
runtime. Every declared target has a build in continuous integration and a
reproducible artefact, and no target is declared supported before its tests and
documentation exist (YEV-IND-06, §31.2).

**Depends on.** Phase 13.

**State.** The row says done, and nothing else in the tree holds that word: `docs/reviews/`
holds no file whose subject is phase 15, so the row was its only status. What the tree carries
is the core's contract (`docs/bootstrap/core.md`, held by `compiler/tests/core_contract.rs`),
two targets (`x86_64-unknown-linux-gnu` and, since 31 December 2026,
`aarch64-unknown-linux-gnu`, every other name refused by `YEV6027` naming both), a
freestanding build (`--freestanding`, `YEV6028`) and the readiness report
(`yev release --readiness <platform>`, `YEV6031` and `YEV6032`). What it does not carry is the
phase's acceptance - "every declared target has a build in continuous integration and a
reproducible artefact": `.github/workflows/ci.yml` is one `ubuntu-latest` job that formats,
lints, builds and tests plus a second job of the long sweeps, so no target has a build of its
own there; the readiness report passes for 1 of the 8 platforms; and the `reproducible`
profile of part 16 §16.4 is still refused by name, so nothing pins a build's bytes.

---

## Phase 16 — The interface framework and the UI engines

**Goal.** Applications with interfaces, in YEV.

**Specification implemented.** Part [19](docs/spec/19-user-interface.md) in full, and
the P0 and P1 interface engines of part [18](docs/spec/18-engines.md).

**Work.** The application model, the component tree, `state`, `computed` and
`binding`; the layout engine with measurement and responsive rules; the rendering
engine with two-dimensional drawing; the state engine with selective updates; the
navigation engine with routes, deep links and state restoration; the animation engine;
the resource engine; the input engine; the accessibility engine with its semantics
tree; the localisation engine with RTL; the theme system; the preview in Studio.

**Acceptance.** A multi-screen application with state, navigation, a list with
virtualisation and an accessible form runs on the desktop target. Only the affected
part of the tree updates on a state change, proven by a render-count test. Every
visible element exposes a name, a role, a value and a state in the semantics tree, and
an accessibility test walks the tree rather than the pixels (YEV-UI-11). The
Arabic right-to-left layout is tested, not assumed.

**Depends on.** Phase 14.

**State.** In progress, and this paragraph states the phase's status rather than a stage's.
Stage 16 closed and was reviewed at `0cc2fc3` in `docs/reviews/phase-16-3.md` - "This is the
close of stage 16", verdict "The stage holds", 36 rendered rows matched to the 36 delivered
catalogue rows, 901 passed over 76 result lines with 0 failed - and the review records the one
claim nothing holds: the census. What the phase holds on main is the record corrections, the
component tree and its render, the accessibility record every element carries, reactive state,
layout and the mask predicate, and 36 of the 79 catalogue components delivered. What it does
not hold is the rest of the Work list: the animation engine, the theme system, localisation
and RTL, a semantics tree, virtualisation, the navigation engine with routes, deep links and
state restoration, the rendering engine with two-dimensional drawing, the resource engine, the
input engine, the application model and the Studio preview. Three of the four Acceptance items
are not held: the multi-screen application with a virtualised list and an accessible form, the
accessibility test that walks the tree, and the Arabic right-to-left test.

---

## Phase 17 — Mobile platform and the platform bridges

**Goal.** A YEV application on Android and iOS, written only in YEV.

**Specification implemented.** Part [32](docs/spec/32-mobile-platform.md), part
[21](docs/spec/21-interop-and-platform-boundaries.md), part
[24](docs/spec/24-security-privacy-and-accessibility.md) §24.5 to §24.8, part
[25](docs/spec/25-platform-targets-and-packaging.md) §25.2 to §25.7.

**Work.** The mobile application model and its pipeline; the platform adapters for
Android and then iOS; the capability layer and the permission broker with its seven
states; the lifecycle engine and the background scheduler with the platform's real
constraints; local database, secure storage, network and offline sync; notifications
and deep links; the privacy manifest and the SBOM; the release manager and the
signing flow through each platform's official tools.

**Q-07 is open, and this phase builds with it open.** Part 04 §4.2 states YEV-ARCH-03:
the relationship between Mobile IR and YIR must be defined before the mobile pipeline
is implemented, because a second representation with no defined relationship to YIR
would leave every later tool - the debugger, the optimiser, the ABI - reading one of
two things. The merge did not answer it; it turned the question into that requirement.
What the merged specification does say is that no part defines a Mobile IR stage:
"Mobile IR" appears in four documents and five places - the architecture table (§4.1)
and YEV-ARCH-03's own paragraph (§4.2), the glossary, the risk list, and Q-07 itself -
and no part defines it as a stage: part 16 defines YIR as the one representation the
back end lowers, and part 32 never names it. So nothing this phase builds can depend on one
reading of the question: its items are library values and state machines - a
capability seam, a permission broker, a lifecycle contract, data policies - that lower
into YIR like any other YEV source. The question closes when the author picks among
the three readings in `docs/spec/OPEN-QUESTIONS.md` Q-07, or when a first item that
would need a second pipeline layer is proposed - and that item stops the phase until
the answer is recorded, rather than being built on a reading nobody chose.

**Acceptance.** The reference application of YEV-ACC-20 — sign-in, navigation, a data
model, a local database, a network call, a camera or image use, a notification, secure
storage, synchronisation and accessibility — is built from one YEV source for both
platforms, and its declared behaviour is compared across them. Permission refusal,
permission revocation while running, loss of connection and process restart are all
tested (YEV-ACC-10 to YEV-ACC-19). The package is signed with the platform's official
tools and installs on a real device. No application logic is written in Kotlin, Java,
Swift or Objective-C: a repository test fails if a platform-language file appears in
the application source tree.

**Depends on.** Phase 16.

**State.** In progress. Built: the capability seam with twelve capabilities
(`bootstrap/mobile/capability.yev`), the permission broker with its seven states, every
capability answered for every state over 84 cases (`permission.yev`,
`compiler/tests/mobile_permissions.rs`), the lifecycle contract (`lifecycle.yev`), the data
policy (`data.yev`), the adapter seam (`adapter.yev`) and the refusal path
(`refusal_is_not_fatal.yev`) - six files, 640 lines, fourteen tests - the eighteen interfaces
of part 32 §32.7 fixed in `docs/mobile/api.md`, one of them - `Device.capabilities()` - answered
on the arm by this file and the other seventeen nowhere, and the AArch64 back end the pipeline
needs (`compiler/src/aarch64.rs`, `compiler/src/native_arm64.rs`, `compiler/src/target.rs`,
133 tests over `compiler/tests/aarch64_{encoding,print,program}.rs`, CI installing
`qemu-user`), so `yev build --target aarch64-unknown-linux-gnu` produces a file. Not built:
seventeen of the eighteen interfaces, an Android or iOS adapter (only the refusal path is
tested), notifications and deep links, a local database, secure storage, network and offline
sync, the background scheduler, the privacy manifest and the SBOM, the release manager and
signing, and the reference application of YEV-ACC-20. Q-07 is still open, which the section
above says stops the phase at the first item that needs a second pipeline layer. Part 32
§32.10 still says nothing in the part exists; that mismatch is recorded as Q-26 in
`docs/spec/OPEN-QUESTIONS.md`.

---

## Phase 18 — Engines beyond the core

**Goal.** The rest of the engine catalogue, in priority order.

**Specification implemented.** Part [18](docs/spec/18-engines.md) for the P2 and P3
engines; part [20](docs/spec/20-standard-library.md) §20.13 to §20.17.

**Work.** Media and the media session; the 3D graphics engine; device engines beyond
the mobile set; the plugin engine with capability isolation; the ML engine through
trusted back ends; the cloud engine with distributed builds and CI integration.

**Acceptance.** Each engine lands with a behavioural description, tests, documented
constraints and a compatibility report, which is what YEV-ENG-01 and YEV-TOOL-04
require. An engine whose name appears in this repository without those is a defect,
and a documentation test checks that every named engine has a status.

**Depends on.** Phase 17.

**State.** Not started. No engine of the P2 and P3 catalogue is in the tree: `compiler/src`
holds no engine module, `bootstrap/` holds none, and part 18 §18.3 says none exists. This
phase has no review and no test, so the row's word is its only status.

---

## Phase 19 — The host out of the path a project needs

**Goal.** A YEV project is built by YEV alone, on a machine that has no host toolchain, and the
compiler that ships is the one Phase 13 built with itself.

**Specification implemented.** Part [01](docs/spec/01-vision-and-scope.md) §1.1, §1.2 and
YEV-SCOPE-02, and part [31](docs/spec/31-independence-and-native-toolchain.md) §31.8's trust
chain.

**Work.** YEV is a language of its own, not a facade over another language, and YEV-SCOPE-02
allows host code inside the bootstrap while refusing to let a project depend on it. Phase 13
made the compiler a YEV program that builds itself. This phase takes the last host step out of
the path a project walks: the compiler, the build tool and the package manager a project uses
are the ones built by the YEV compiler, Stage 0 is kept only as the recorded identity and the
trust chain is written down from it to the shipped artifact, and a clean machine with no host
toolchain builds YEV from the repository and builds a project with it.

**Acceptance.** On a machine with no host toolchain installed, the repository builds the
compiler and a project compiles and runs with it. The artifact the repository ships records the
compiler that built it, and that compiler is a YEV compiler. Two builds from the same inputs on
two such machines produce identical artifacts. The trust chain from Stage 0 to the shipped
artifact is written in the repository, and a party outside the project repeats the build from
the repository alone and records the result.

**Depends on.** Phase 13 for the self-hosted compiler, and on Phases 14 and 15 for the build
tool and the runtime a project touches.

**State.** Not started. What it does not repeat is Phase 13's work: the compiler building
itself and the reproducible fixed point are that phase's acceptance, and this one starts from
the compiler it produced.

---

## Phase 20 — The vocabulary frozen for release 1.0

**Goal.** The reserved-word list is fixed, so a program written against the language stays a
program the language accepts.

**Specification implemented.** Part [06](docs/spec/06-lexical-structure.md) §6.2 and YEV-LEX-08,
which says the final list MUST be fixed before release 1.0, with YEV-LEX-09 on what a new word
costs.

**Work.** Every word part 06 §6.2 reserves is either implemented by a phase before this one or
freed, and the ones that stay reserved without a meaning say which phase would give them one.
`actor` is the case this phase inherits: an actor is built as a task looping on `receive`
(part [13](docs/spec/13-concurrency.md) §13.5.8), the keyword was decided against at the end of
Phase 9B, and the word is kept so the language can add the keyword later without breaking a
program that used the name.

**Acceptance.** Every word in part 06 §6.2 is implemented, freed, or recorded here with the phase
that would implement it. The compiler's reserved list and the specification's list are the same
list, checked by a test. A program that uses a freed word as a name compiles, and one that uses a
reserved word as a name is refused where it is written (`YEV1010`).

**Depends on.** Phase 19, because the vocabulary cannot be frozen before the language it names
has stopped growing.

**State.** Not started. The decision it inherits is written in part 06 §6.3 and part 13 §13.5.8.

---

## Phase 21 — A release anyone can install

**Goal.** A versioned toolchain a person can download and run without building it.

**Specification implemented.** Part [26](docs/spec/26-governance-and-versioning.md) and part
[25](docs/spec/25-platform-targets-and-packaging.md).

**Work.** An archive per platform the target matrix supports, with the compiler binary inside
it; a checksum published beside it; the version the archive answers to `yev --version`; and a
stated support boundary - which platforms, which target, and what the archive does not
include.

**Acceptance.** A person downloads an archive for a platform the matrix supports, runs the
compiler out of it without building anything, and `yev --version` reports the version the
archive was published as; the checksum beside it matches the archive.

**Depends on.** Phase 13, and on Phase 15 for the matrix the archive is published per platform
of.

**State.** Not started. It is not Phase 15's: that phase owns the target matrix and the
packaging formats, and this one owns a download a stranger can use.

---

## Recorded for a later phase

Work found while building that is sound and does not belong in the phase that found it. A row
here is a promise of a phase, not of a date.

| What | Why it waits | Where it belongs |
| --- | --- | --- |
| The artefact-size half of Phase 10's reflection acceptance: a release build with reflection disabled producing a smaller artefact | There is no artefact to measure until the native back end produces one; a program today is an interpreted tree, and measuring the size of a tree would be a number about this compiler rather than about the language (part [14](docs/spec/14-metaprogramming-and-reflection.md) §14.6) | the phase with a native back end, Phase 11 |
| A send-only handle on a channel, so an actor can hand out the right to send without the right to take | A `Channel<T>` is one handle with two ends, so a task given the mailbox of an actor can also receive from it (part [13](docs/spec/13-concurrency.md) §13.5.8). Closing it needs a capability on one end, which §13.1 does not have and which touches the type rules for every handle the language carries | the phase that gives channels two types, one per end |
| A function that cannot suspend is assignable where a function that may suspend is expected | It is sound and the language refuses it today, because two function types are the same type only when their effects agree (part [07](docs/spec/07-types-and-values.md) §7.2). Widening that rule touches every inference and every case that has a function value in it, so it wants its own commit and its own review rather than a fix inside Phase 9B | the phase that next touches function types and inference |
| Constructing a `pub` struct declared in another module (`Plain(4)` in the entry module gives `YEV3009`, `shapes.Plain(4)` gives `YEV3005`) | Functions in that module are reachable and part [05](docs/spec/05-projects-modules-and-imports.md) §5.6 says a `pub` struct is reachable, so the gap is in the reach of a type's constructor rather than in the rule | the phase that owns part 05's module reach |
| A template that resolves its free names where it is declared, the stronger form of macro hygiene | The implemented form expands a template into the call site, so a free name in it resolves where the call is written; a compile-time name context of its own is a piece of the macro system this subset does not have, and part [14](docs/spec/14-metaprogramming-and-reflection.md) §14.2 states the boundary and YEV-META-02 is written to it | the phase that gives macros a name context of their own |

## How a phase is finished

A phase is finished when all of the following hold on the pushed commit:

1. `cargo fmt --check` reports no change.
2. `cargo clippy --all-targets -- -D warnings` is clean.
3. `cargo test` passes, including the conformance suite.
4. Every example runs and produces its expected output.
5. The phase's own acceptance tests, written in the phase, pass.
6. The continuous integration run on GitHub is green, checked on GitHub rather than
   assumed.
7. The specification parts the phase implements are updated where the implementation
   revealed that the part was wrong, and the change is recorded in the commit message.

If a phase cannot be finished honestly, it stops at the true boundary: the unfinished
part is named in the commit message and in this file, and nothing is described as
working that does not work. A stub is never presented as an implementation, and a test
is never weakened to make a phase look finished.

## What this plan does not promise

It does not promise a date for any phase. The size of the later phases — ownership
analysis, a native back end, a self-hosted compiler, an interface framework, two
mobile platforms — is measured in years of engineering, not in weeks, and a schedule
invented here would be a claim this repository cannot keep. What the plan promises is
order: each phase is buildable, testable and honest at its own boundary, and no phase
depends on a promise from a later one.
## The arm's text join, and the two cases it still copies

Joining two texts copies both sides into a fresh block, except when the text on the left is the
join's own and its block is the last one the arena handed out. Then the appended bytes are written
past the text's bytes and the bump pointer is moved, so a program that builds a text a piece at a
time copies the piece it is appending and nothing else.

Two things decide that, and the first is not the arena's. `Inst::Bin` carries `in_place`, which the
analysis in `compiler/src/unique.rs` sets when the text on the left is this instruction's own and
its run ends here; a join the analysis did not clear takes the copying routine and leaves both
operands where they were, because a program that still holds the left text would otherwise read the
appended bytes. `yev_text_append` and `yev_text_concat` in `compiler/src/native_arm64.rs` are the
two routines, and the lowering chooses between them from the field, as the reference back end does
from the same field in its `Op::Add` arm.

Inside the growing routine the arena is asked two questions, in this order, and both have to be
answered yes before a byte is written: whether the first text's block ends at `yev_heap_next`, and
whether the grown block's end fits inside the region. A grow that does not fit is not a stop - it
falls through to the copying join, whose own allocation is what stops a run with no room, because
the stop belongs to the allocator and to nothing else.

The first question is answerable at all only because of a sizing rule: on this target a text's block
is its length and nothing else. The allocator writes the count word itself, so every producer asks
for its length alone - the join for `len1 + len2`, the slice for `to - from`, the read for the bytes
it read, and a literal allocates nothing - and `handle + round8(len)` is then exactly the block's
end. The join and the slice each asked for eight bytes more until this change, which made a join's
block end eight bytes past what its length said and a slice's the same; the reference back end asks
for `16 + (to - from)` because an x86-64 text carries a capacity word and a length word, and a port
that kept that sixteen would put this target's block end sixteen bytes past its length.

What it does not cover, and this is the gap that remains: an append to a text with anything
allocated after it copies, which is every text but the arena's last. The analysis reaches a file's
own statements as well as a function's - `lower_main` computes the in-place lists the way
`lower_function` does, which it did not until this change, and the list's in-place push had the same
hole on both back ends.

The numbers, on the same 65,536-byte heap: a text built a piece at a time runs 32,764 turns of a
two-byte piece and stops at 32,765, at the top level of a file or inside a function - both shapes are
one shape now. It is the heap's number, 65,536 less the first block's eight bytes, and the last turn
whose `round8(2t)` fits in that. Before the analysis reached a file's own statements the top-level
shape ran 250 turns and stopped at 251, which is the copying join's number, and 246 before the sizing
change gave the region eight bytes back per allocation; both are history and neither is a number
about the heap. The tests are
`a_text_built_in_a_function_grows_until_the_heap_ends` and
`a_text_built_in_a_loop_stops_where_this_targets_heap_ends` in `compiler/tests/aarch64_program.rs`,
and `a_grown_text_leaves_the_arena_where_an_allocation_would_have` pins the same arithmetic for a
one-byte piece at 65,528, which is what holds the bump pointer to the rounded end rather than the raw
one.

The x86-64 back end does not have the arena's limit at all, and the difference is a word. A text
there carries two words in front of its bytes: the length at `-8`, and a capacity at `-16` that says
how much room the block has. `yev_text_grow` (`compiler/src/native.rs:5853`) appends into the room
that capacity already describes, falling back to the copying join only when the length after the
append would exceed it. The room is not the arena's leftover: it is written by the join that
reserved it (`yev_text_join_room`, `compiler/src/native.rs:5935`), and a literal, a read, a slice or
an ordinary join has capacity equal to its length, so none of them can grow. The arm has no capacity
word, and it does not need one for the case above: the arena's tail is the room, and the block that
ends there is the only one that can use it.
