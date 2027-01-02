# Open questions

Every question below came out of merging the two source documents. Each one records
what the sources say, why they cannot both hold as written, what the merge did in the
meantime, and what it blocks. Nothing here is resolved by preference: a question is
closed only when the author of the design decides it, and the decision is then written
into the part it belongs to.

A question marked **resolved by precedence** is one the source documents answer
themselves: one chapter states that it governs over another. Those are recorded so the
resolution is visible, not because they are still open.

---

## Q-01 — What `let` means — CLOSED, 25 December 2026

**Decision.** Follow the documents: `let` is immutable, `var` is mutable. The
existing examples are migrated to `var` wherever they reassign, and the
conformance suite keeps a case proving that reassigning a `let` is rejected.

**Where it came from.** The design's author, asked directly on 25 December 2026,
answered «لا امشي بنفس الوثيقتين اللغة انجليزي» — go by the two documents as they
are, and the language is English. The documents say `let` cannot be reassigned and
`var` can, so that is the rule.

**State of the work.** Decided and implemented. The `var` keyword and the
enforcement both landed with the lexical freeze (Phase 1, commit `4c098ff`):
assigning to a `let` is `YEV3010`, assigning to a `var` is allowed, and a parameter
is bound once (`YEV3011`). The examples were migrated to `var` where they reassign,
and the conformance suite keeps `let_reassignment`, `var_reassignment` and
`parameter_is_bound_once` so the rule stays pinned.

**The original question, kept for the record.**

**Where it appears.** Draft §6.3 and YEV-LEX-11: `const` for compile-time values,
`let` for values that cannot be reassigned, `var` for values that can be changed. The
bootstrap compiler: `let` declares a variable, and assignment updates it, in
`SPEC.md` §3.6 and in every example in `examples/`.

**The conflict.** If `let` becomes immutable, every existing YEV program that assigns
to a `let` binding stops compiling. If `let` stays mutable, the specification's
`let`/`var` distinction does not exist and `var` has no meaning.

**What the merge did.** Part [06](06-lexical-structure.md) states the specification's
meaning: `let` is immutable, `var` is mutable. The compiler keeps its current
behaviour, and the difference is recorded in §6.4 and in part
[07](07-types-and-values.md) §7.8 as an implementation gap rather than being silently
applied.

**What it blocks.** Phase 2 of [../ROADMAP.md](../../ROADMAP.md). The decision decides
whether Phase 2 migrates the six examples and adds a migration note, or keeps `let`
mutable and drops `var` from the reserved words.

**The question for the author.** Should `let` mean "cannot be reassigned", with `var`
for the mutable case, and should the existing programs be migrated to `var` where they
assign? The alternative is to keep `let` mutable and use `const` alone for the
immutable case.

---

## Q-02 — Exceptions, results, or both

**Where it appears.** Draft §3 decides "`Result`/`Option` for errors and absent
values, with thrown errors whose effect is declared". Draft §12.2 and §12.3 build on
that decision. Draft §28.1 lists as an open decision: "Will YEV adopt exceptions or
`Result` only? **Proposed:** both, with clear guidance towards expected errors."

**The conflict.** One chapter states the model as decided; another lists the same
model as awaiting approval.

**What the merge did.** Part [12](12-errors-and-contracts.md) keeps the stated model
and records the open status in §12.6, with the reading that makes both statements
true: `Result` for expected errors, `throws` for exceptional flow, both available,
neither replacing the other.

**What it blocks.** Phase 6. The error model shapes the standard library signatures in
part [20](20-standard-library.md), so the standard library cannot be frozen before it.

---

## Q-03 — `null` and optional types

**Where it appears.** Draft §7.3: "`null` is not the default value of any type"; the
language uses `?T` and `Option<T>`.

**The conflict.** A type named `null` that a program can hold, print and compare is the
opposite of "no type has a null default".

**Closed in Phase 2.** YEV has no `null`. Absence is `none`, and `none` is a value of
an optional type only: a program that writes `let x: ?Int64 = none` says what may be
absent, and a program that writes `let x = none` is refused because the type has to
come from somewhere (`YEV3021`). `?T` and `Option<T>` are the same type, written the
short way in a declaration and the explicit way in an interface. A `?T` is used as a
`T` only after a check (`if (x != none)`) or with a fallback (`x ?? 0`), and neither
form is implicit (YEV-TYPE-05).

**Where it is recorded.** Part [07](07-types-and-values.md) §7.3 and §7.8, part
[12](12-errors-and-contracts.md) §12.7, and the conformance cases
`null_and_equality`, `optional_fallback`, `optional_narrowing` and `none_needs_a_type`.

---

## Q-04 — The default indexing unit for text

**Where it appears.** Draft §7.1 requires indexing by byte, code point or grapheme to
be explicit. Draft §20.2 defines `length` as "the number of units according to a
declared definition, with a separate interface for grapheme length", without declaring
the definition.

**The conflict.** "Explicit" is a rule; a library needs a default. If `length` returns
bytes, Arabic text reports a length roughly twice its visible characters, and a
grapheme interface becomes the only correct one for user-visible counts.

**What the merge did.** Part [07](07-types-and-values.md) keeps the rule (YEV-TYPE-01)
and names the missing default. Part [20](20-standard-library.md) §20.2 repeats the
proposal without choosing.

**What it blocks.** Phase 8, the standard library. It also decides whether text
indexing is a language-level operator or a library interface.

**The question for the author.** Should the default be the Unicode code point (simple,
predictable, wrong for emoji and combining marks), or the grapheme cluster (correct for
what a user sees, slower)?

---

## Q-05 — Unicode normalization and confusable characters

**Where it appears.** Draft §6.1 requires names to allow Unicode letters "according to
a defined normalization policy, with a warning about visually confusable characters".
The bootstrap compiler allows any Unicode letter in a name and performs no
normalization and no confusable check.

**The conflict.** Two names that look identical on screen can be different identifiers.
For a language whose author writes in Arabic, where the same letter can be written with
different code points, this is a real hazard, not a theoretical one.

**What the merge did.** Part [06](06-lexical-structure.md) keeps the requirement
(YEV-LEX-03) and states that the form and the rule are undecided.

**State after the author's answer of 25 December 2026.** Still open: the documents
do not decide it, and the instruction was to follow the documents. The conservative
reading stands and is what Phase 1 implements: no normalization, no silent pass, and
a warning only where two names would actually collide in one scope. Changing it
later is therefore a visible, tested change rather than a silent one.

**What it blocks.** Phase 1: the lexical surface cannot be frozen without it.

**The question for the author.** Should identifiers be normalized to NFC on input, with
a warning when two identifiers in one scope collide after normalization? And should a
confusable-character warning be an error or a warning?

---

## Q-06 — The width of `Int`

**Where it appears.** Draft §7.1: `Int` and `UInt` are synonyms for the platform ABI
size, "and that must be documented; fixed sizes are better at interfaces". The
bootstrap compiler: `int` is a signed 64-bit integer, always.

**The conflict.** A platform-sized `Int` is 64 bits on every target the first release
names (ARM64, x86-64), so the two agree today and would disagree the moment a 32-bit
target is added.

**What the merge did.** Part [07](07-types-and-values.md) keeps the proposal
(YEV-TYPE-02) and notes the compiler's fixed width.

**What it blocks.** Phase 12, the ABI. The answer decides whether `Int` is a distinct
type from `Int64` or an alias of it, and aliasing or distinctness is a binary decision.

---

## Q-07 — Mobile IR against YIR

**Where it appears.** Draft §4 and §16.2 define YIR as the one intermediate
representation, typed, verified and lowered by the native back end. Mobile §3 defines
"YEV Mobile IR" as an intermediate representation of interfaces, state, tasks and
device calls, and lists it as a separate pipeline layer between the front end and the
optimiser.

**The conflict.** If Mobile IR is a second representation, the compiler has two IRs
with no defined relationship, and every later tool (debugger, optimiser, ABI) has to
know which one it is reading.

**What the merge did.** Part [04](04-ecosystem-architecture.md) keeps both descriptions
and states the decision as a requirement (YEV-ARCH-03) rather than choosing one.

**What it blocks.** Phase 11 (YIR) and Phase 16 (the interface framework). It must be
settled before either is implemented, because the answer changes the pipeline.

**The question for the author.** Is Mobile IR a specialised dialect of YIR (the
preferred reading here, because it keeps one representation), a lower layer above it,
or a genuinely separate representation with a defined conversion?

---

## Q-08 — Engine priority conflicts

**Where it appears.** Draft §18 grades the engine catalogue. Mobile §16 and Appendix A
grade the mobile extensions.

**The conflicts, item by item.**

| Engine | Draft §18 | Mobile Appendix A | The merge keeps |
| --- | --- | --- | --- |
| Accessibility | P1 | P0 | The higher grade, P0, in part [18](18-engines.md) §18.2. |
| Animation and graphics | P1 | P1 for animation, P0 for the graphics base | Recorded in §18.2. |
| On-device AI | YEV ML Engine at P3 | On-Device AI at P2 | The higher grade, P2, for the mobile engine; the general ML engine stays P3. |
| Camera, media and files | YEV Device Engine at P2 | P0 for camera, media picker and files | The higher grade for the mobile subset. |
| Location, sensors, Bluetooth | YEV Device Engine at P2 | P1 | The higher grade, P1. |

**What the merge did.** Part [18](18-engines.md) §18.2 records the difference and
states that the higher grade holds until the author decides.

**What it blocks.** Phase 16 and Phase 17 sequencing. A P0 engine belongs in the first
mobile milestone; a P2 engine does not.

**The question for the author.** Confirm the higher grade in each row, or state the
intended grade for each engine.

---

## Q-09 — Three milestone ladders with one set of names

**Where it appears.** Draft §27 defines milestones M0 to M9. Draft §31.12 defines
"the roadmap amendment" as M0 to M6. Mobile §16 defines M0 to M5 for the mobile
extensions.

**The conflict.** The same names, M0 to M5, mean different things in the platform
ladder and the mobile ladder, and the two platform ladders disagree about what M0 to
M2 contain.

**What the merge did.** Draft §31.13 states that chapter 31's policy governs over any
earlier wording, so the amended platform ladder governs the platform. Part
[27](27-milestones-and-acceptance.md) presents the amended platform ladder as M0 to M6
and renames the mobile ladder MOB-0 to MOB-5. Every outcome from the earlier M0 to M9
ladder is preserved in the amended ladder or in the phase plan, and none is dropped.

**What it blocks.** Nothing mechanically, but it is a naming decision the author should
confirm, because the milestones appear in public documentation.

---

## Q-10 — LLVM: starting point or forbidden dependency

**Where it appears.** Draft §2's comparison table says "own the language's interface
and YEV's own intermediate representation, with an LLVM back end as a practical
starting point for code generation". Draft §16.2 allows LLVM as a temporary bridge.
Draft §31.2 says a stable specification must not depend on LLVM, and §31.13 states that
the chapter's policy takes precedence over earlier wording.

**Resolution: resolved by precedence.** Part
[31](31-independence-and-native-toolchain.md) §31.10 records the precedence rule, and
part [02](02-prior-art.md) and part [16](16-compiler-and-ir.md) both point to it. LLVM
is an optional transitional tool for the bootstrap and the tests, never part of YEV's
semantics.

---

## Q-11 — The mobile document's scope against the ecosystem's scope

**Where it appears.** Mobile §1.4 excludes desktop applications, servers as products,
the web and WebAssembly as an application platform, embedded systems, standalone game
engines and replacing the system kernel. Draft §25 targets Windows, macOS, Linux, the
web, servers and embedded devices, and draft §18 includes a 3D graphics engine, an ML
engine and a cloud engine.

**Why this is not a conflict.** The mobile document says these things are outside its
own scope; it does not say they are outside YEV. The merge keeps both: part
[01](01-vision-and-scope.md) §1.5 states the mobile scope as a scope statement, and
parts [18](18-engines.md) and [25](25-platform-targets-and-packaging.md) keep the wider
target list.

**What the merge did.** Nothing was deleted. The distinction is recorded so that a
reader does not conclude that YEV has no server or web story because the mobile
document does not cover it.

---

## Q-12 — Which language the keywords are written in — CLOSED, 25 December 2026

**Decision.** English keywords. The documents list English keywords, and the
instruction is to follow the documents.

**Where it came from.** The design's author, 25 December 2026:
«لا امشي بنفس الوثيقتين اللغة انجليزي» — go by the two documents, the language is
English.

**What it means in practice.** Identifiers may still be written in any language,
including Arabic, exactly as part 06 §6.1 and the compiler already allow. What is
English is the reserved vocabulary: `let`, `fn`, `if`, `match`, `application` and
the rest of the table in §6.2. An Arabic keyword set is not part of 1.0; if it is
ever wanted, it becomes a language edition of its own, not a change to this one.

**The original question, kept for the record.**

**Where it appears.** `SPEC.md` §5 lists as an open question: "Which natural language
the keywords are written in, whether an Arabic keyword set is a first-class option, and
the rules for Unicode identifiers and normalization." Draft §6.2 gives the reserved
words in English only, and never answers the Arabic question.

**The conflict.** The bootstrap compiler already accepts identifiers in any language,
including Arabic, and the design's author writes in Arabic. An Arabic keyword set is
either a first-class option or it is not, and the specification does not say.

**What the merge did.** Part [06](06-lexical-structure.md) keeps the English reserved
words as the proposal and does not invent an Arabic set. The question is recorded here
because the source documents leave it open.

**What it blocks.** Phase 1, the lexical freeze, and every subsequent keyword.

**The question for the author.** Should YEV have an official Arabic keyword set
alongside the English one, with both accepted by the compiler, or one keyword language
only?

---

## Q-13 — Macros in version 1.0

**Where it appears.** Draft §14.2 states that the language must support hygienic
compile-time macros. Draft §28.1 lists as an open decision whether the language will
include macros in 1.0, proposing an annotation system first and macros after the
compiler stabilises.

**The conflict.** A must-support requirement against a proposal to defer.

**What the merge did.** Part [14](14-metaprogramming-and-reflection.md) keeps the
requirement (YEV-META-02) and treats the sequencing as a milestone decision, which
part [27](27-milestones-and-acceptance.md) places in the phase plan rather than in the
language rules.

**What it blocks.** Phase 10 only. No other part depends on macros.

---

## Q-14 — The precision and scale of `Decimal`

**Where it appears.** Draft §7.1 lists `Decimal` as "exact decimal precision; not a
substitute for `Float` in graphics". No precision, scale or rounding rule is given
anywhere in either document.

**The conflict.** A financial type without a declared precision cannot be implemented
consistently, and a language that leaves it to the implementation produces different
totals on different targets.

**What the merge did.** Part [07](07-types-and-values.md) keeps `Decimal` as proposed
and records the gap here.

**What it blocks.** Phase 2. The type cannot enter the type checker before its
representation is fixed.

**The question for the author.** Should `Decimal` be a 128-bit decimal with 34
significant digits (the IEEE 754 decimal128 shape), or a parameterised type such as
`Decimal<precision, scale>`?

---

## Q-15 — The unresolved questions inherited from `SPEC.md`

`SPEC.md` §5 lists fifteen questions the bootstrap phase left open. The merged
specification answers most of them. The table records the state of each, so that
`SPEC.md` can be reduced to a description of the implementation without losing a
question.

| `SPEC.md` question | State after the merge |
| --- | --- |
| 1. Type system: static or gradual, inference, generics, effects | Answered: static with inference (part [03](03-design-principles.md), part [07](07-types-and-values.md)). |
| 2. Data: which built-in types, values against references, mutability | Answered in outline: part [07](07-types-and-values.md) and part [09](09-object-model.md); the details belong to Phase 3. |
| 3. Memory: collection, ownership, regions, reference counting | Answered: ownership and borrowing, no stop-the-world collector (part [11](11-memory-and-ownership.md)). |
| 4. Modules and packages: the unit, visibility, versioning, the registry | Answered (part [05](05-projects-modules-and-imports.md), part [15](15-packages-and-supply-chain.md)). |
| 5. Errors: exceptions, results, or both | Partly answered; Q-02 above is the remaining decision. |
| 6. Concurrency: threads, actors, async, or none in the core | Answered: structured concurrency with async and actors in the language (part [13](13-concurrency.md)). |
| 7. Keywords: which natural language, Arabic as a first-class option | Not answered by either source document; Q-12 above. |
| 8. Numbers: widths, arbitrary precision, mixing | Answered in outline (part [07](07-types-and-values.md)); Q-06 and Q-14 remain. |
| 9. Text: indexing unit, interpolation, encoding at boundaries | Partly answered; Q-04 above is the remaining decision. |
| 10. Standard library scope: language against official package | Answered (part [20](20-standard-library.md), including §20.17). |
| 11. Application engines: what an engine is and how a program reaches it | Answered (part [18](18-engines.md), part [19](19-user-interface.md)). |
| 12. Backend: machine code or an intermediate representation, targets, ABI, FFI | Answered (part [16](16-compiler-and-ir.md), part [31](31-independence-and-native-toolchain.md)). |
| 13. Tooling contracts: formatter output, language server, test syntax | Answered in outline (part [22](22-tooling.md), part [23](23-testing-debugging-and-performance.md)). |
| 14. The bootstrap milestone: which subset, how equivalence is proven | Answered (part [31](31-independence-and-native-toolchain.md) §31.8). |
| 15. Compatibility: versioning, deprecation, when breaking is allowed | Answered (part [26](26-governance-and-versioning.md)). |

---

## Q-16 — The independence claim inside the mobile document

**Where it appears.** The mobile extension document states that it is an independent
document that does not merge, edit or re-edit any other document.

**Why this is not a conflict.** That sentence describes the mobile document's own
authorship, not a prohibition on a third document merging it. This specification
directory is a third document: it merges the two, and both originals are kept unchanged
in `source/`. The merge is recorded here so the relationship is explicit.

---

## Q-17 — Whether the assembler's mnemonic set is derived from the emitter's own sites

**What is open.** `the_assembler_accepts_exactly_the_mnemonics_the_back_end_emits` compares the
assembler's table with what the back end emits over the corpus plus one watched program. That is a
sample of what the back end *can* emit, not the set: a mnemonic a profile writes and no corpus case
reaches is in the table and not in the comparison's input, which is how `lahf` and `sahf` went
missing from the table until a watch build refused them.

**The options.** (a) Keep the corpus-and-profiles comparison, which is a test about behaviour and
breaks only when behaviour changes. (b) Derive the set from `native.rs`'s own instruction strings,
which is exact and is a test about the source's shape: it breaks when an arm is reworded, and it
would have to parse Rust. (c) Generate the table from the emitter, so the two cannot disagree.

**The timing, and why it is not now.** The question is cheap while the table has one architecture
and stops being answerable by reading when it has two. It is to be decided when the AArch64 form
table arrives, and until then (a) stands with the corpus and the watch profile as its input.

**Where it appears.** `compiler/src/yma.rs`, `compiler/src/yma_forms.rs` and
`compiler/tests/yma.rs`.

---

## Q-18 — How a target that is not Linux makes the runtime's calls

**What is open.** The runtime makes five calls itself: read, write, open, close and exit, written
into the emitted text as a number in `%rax` and a `syscall`. What a second target does with them is
not in the specification. Part 31 §31.2 makes the processor's manual the reference for what an
instruction means and says nothing about how a call is made; part 25 §25.1 names the platforms and
not their interfaces.

**What the sources say, for Android.** An Android application process runs under a seccomp filter
installed in zygote that allows the syscalls bionic exposes and kills the process on any other -
`SIGSYS`, "seccomp prevented call to disallowed system call" (Android Developers Blog, "Seccomp
filter in Android O", 20 July 2017,
https://android-developers.googleblog.com/2017/07/seccomp-filter-in-android-o.html). And **arm64 has
no `open` syscall**: the kernel's `asm-generic/unistd.h` has `__NR_openat 56`, `__NR_close 57`,
`__NR_read 63`, `__NR_write 64`, `__NR_exit 93`, and no `__NR_open`
(https://raw.githubusercontent.com/torvalds/linux/master/include/uapi/asm-generic/unistd.h). So on
Android, `open` is not a different number for the same call - it is a different call with an extra
argument, and failure is reported the way a library reports it: -1 with `errno` set, not -errno in
the result register.

**The options.** (a) Keep a table of five numbers per target, which cannot express Android's `open`
at all. (b) A per-call description with three parts - what the call is, how the target makes it (a
syscall number, or a symbol to call), and how failure is reported (a negative result, or -1 with
`errno`) - with Linux supplying numbers and Android and iOS supplying symbols. (c) Two separate
emitters, one per shape.

**Recommendation, and why it is a recommendation.** (b). It is the only one of the three that
expresses Android's `open`, and it makes the two mobile targets one shape rather than two: iOS
forbids direct syscalls outright, so it and Android are the same case and Linux is the special one.
(c) duplicates the runtime text. Cost of (b): the runtime's call sites become descriptions rather
than constants, and the one target that works today has to produce byte-identical text through the
new shape - which is the gate that decides whether the seam is too wide.

**Where it appears.** `compiler/src/native.rs`, the runtime text; part 25 §25.1 and part 31 §31.2
are the parts it would touch if it were decided.

---

## Q-19 — Part 17 §17.4 says the build uses the host's `as` and `ld`, and it does not

**What is open.** Part 17 §17.4 says: "`yev build` writes an ELF object for
`x86_64-unknown-linux-gnu`, links it with the host `as` and `ld`, and the result runs". The tree no
longer does that. The build path assembles with this repository's own assembler and links with its
own linker; nothing in `compiler/src/` starts `as` or `ld`. The landing that changed it is the one
whose subject is that the assembler and the linker the build uses are this repository's.

**Why it is a proposal and not an edit.** Part 17 is the specification and its sentences are the
owner's. This entry records what the document says, what the tree does, and the sentence proposed in
its place; nothing in §17.4 has been changed.

**What else in the same paragraph the AArch64 work has overtaken.** These are listed rather than
rewritten, and the first two are descriptions of what is implemented rather than requirements:

- "an ELF object for `x86_64-unknown-linux-gnu`" - the object writer now takes a machine, and there
  is a second machine it can write for, `EM_AARCH64` (183). The sentence names one target where the
  tree has two.
- "links it with the host `as` and `ld`" - false, as above.
- "a compiled program allocates from a `.bss` arena of 8,388,608 bytes by default" - true of the
  x86-64 back end, which is the only one that emits a program's code so far; the sentence does not
  say which target it describes, and once the AArch64 back end emits a program it will describe two.
- "`--arena-bytes 2147483648` fails at the link, because every reference to the arena is PC-relative
  and reaches 2 GiB and no further" - a fact about x86-64's `RIP`-relative addressing. AArch64's
  `ADRP` reaches ±4 GiB in pages and its `ADR` reaches ±1 MiB, so the ceiling and the failure are
  not the same on the second target, and the sentence is a claim about one of them.

**The sentence proposed.** "`yev build` writes an ELF object for the target the back end is
building for - `x86_64-unknown-linux-gnu` today, with an AArch64 target behind the same writers -
and assembles and links it with this repository's own assembler and linker, so a build needs no
host toolchain; the result runs."

**Recommendation.** Take the proposed sentence, and add "on x86-64" to the arena and `--arena-bytes`
sentences until the AArch64 back end emits a program and the limits are measured there too. This is
a proposal awaiting a decision; it is not a change to the document.

## Q-20 — Where an AArch64 argument goes once the registers run out

**The question.** The AArch64 procedure call standard passes the first eight integer arguments in
`x0` to `x7` and the rest on the stack. The back end implements the first half: a parameter past the
eighth is refused by name, with the parameter's index and the sentence saying that the ones after
it go on the stack, which it does not write yet. The specification does not say how a parameter that
arrives on the stack is named inside the callee, so there is nothing to implement against until it
does.

**What the standard settles, and what it leaves to the implementation.** The standard settles where
the argument goes - on the stack, at the caller's `sp` when the call is made, sixteen-byte aligned,
in order - and where a callee finds it: above its own frame, at the address it had on entry. What it
does not settle is how a program names it, because that is not a question about the machine. A
back end has to choose whether the callee copies a stack argument into its own frame at entry, or
reads it in place through the incoming stack pointer, which it would then have to keep.

**The proposal.** Read it in place, from the address `sp` had on entry, and keep that address in a
callee-saved register for the life of the function, because every later stack adjustment moves `sp`.
Copying into the frame at entry is the alternative and costs a load and a store per argument; it is
simpler to read and it makes a parameter's address a frame offset like any other value's.

**Recommendation.** Take the copy: this back end already keeps every value in a frame slot, so a
parameter that arrives on the stack would land where every other value lives, and the function would
have one addressing rule rather than two. The cost is one load and one store per stack argument,
which is nothing next to a rule that has two cases.

**Not implemented either way.** The refusal is the current state, and it is honest: a program with a
ninth parameter is told which parameter and why.

## Q-21 — How a native program receives a value from outside itself

**The question.** Every value a program compiled for AArch64 prints today was written into the
program. Part 20 lists `open`, `create` and `read_text` among the language's builtins, and part 17
§17.4 says the bootstrap has no runtime in the specification's sense - a back end and the smallest
runtime that back end needs. Nothing in the specification says how a *native* program receives input:
not a file's contents, not the standard input, and not the arguments the program was started with.
`yev run` takes a program and interprets it; `yev build` writes a program that runs on its own.

**What the machine settles.** On Linux for AArch64 the kernel enters the program at its entry point
with the initial stack laid out for it: the argument count at `sp`, the argument pointers after it,
then the environment. The three calls a program needs to read a file are in `asm-generic/unistd.h`:
`openat` 56, `read` 63 and `close` 57, and the runtime already writes with 64. None of that is a
choice the specification has to make; it is where the value comes from.

**What the specification has to settle.** Which of the three the language promises - a file named by
the program, the standard input, or the arguments the program was started with - because each one
changes what a program is allowed to assume. A file needs a path, which is a string, which needs the
text the language already has. The standard input needs a decision about when reading stops. The
arguments need a decision about encoding and about what the program does with a count it did not ask
for.

**The proposal.** `read_text(path)` is the first one, because the language already has it and the
back end therefore needs no new builtin, no new name in the checker's list and no new type: a
program that prints what it read is a program whose value came from outside it, which is the
capability. The standard input and the arguments follow when something asks for them, and each gets
its own question here when it does.

**What `read_text` needs from the back end, measured rather than assumed.** A writable buffer. The
AArch64 assembler has three directives - `.text`, `.globl` and `.ascii` - and no `.bss` and no
`.space`, so there is nowhere for a buffer to live yet; the linker does place sections by permission
and a writable section would be mapped writable, so the missing piece is the assembler's, not the
linker's. The text a program reads also has to be a value the language can hold: the x86-64 runtime
carries a text as a handle to its bytes with the length in the eight bytes before them, and that
shape is what a reader would produce.

**Recommendation.** Add `.bss` and a size to the AArch64 assembler's directives as its own patch,
then `read_text` as the next: the first is a fact about the object format, and the second is a
capability that depends on it.

## Q-23 - The size of the region a native program can address

**The question.** Part 16 §600 puts a limit on the bytes one read holds: a file larger than it stops
the run with YEV5034, and a file of exactly that many bytes is read. The interpreter and the x86-64
back end both hold a mebibyte. The AArch64 back end holds thirty-two kilobytes, and that is this
target's number rather than the language's.

**Why it is smaller, measured.** This code names memory with `adr`, which reaches one mebibyte from
the instruction, and the region a program reads into has to be addressable from `.text`. A mebibyte
of scratch plus a mebibyte of heap puts the region past that reach and the linker refuses the
program: YEV6033, "the `adr` at 0x401124 reaches 2170589 bytes, and an `ADR` reaches -1048576 to
1048575". This assembler has no `adrp` and no low-twelve relocation, so there is no instruction here
that reaches further.

**The proposal.** Add `adrp` and the `:lo12:` form to the assembler and the linker - a page-relative
high half and a low twelve bits - and the region can be as large as the language says. Until then the
limit is declared, documented and refused visibly: a file larger than thirty-two kilobytes stops the
run naming the limit, and a file of exactly thirty-two kilobytes is read.

**What is not a question.** The limit is not the region's size and not the heap's: it is a stated
number the refusal names, so a program can tell a file it could not read from a file it did not try.

## Q-24 — A function whose frame passes four thousand and ninety-five slots

**The question.** This back end keeps every value in a slot of the frame and addresses a slot as a
displacement from `sp`. The displacement is twelve bits of transfers of eight bytes, so a frame holds
4095 slots and no more. The specification does not say what a program with a larger function means,
and today the assembler refuses it: two thousand six hundred and fifty prints in one function stop
with a diagnostic that says the displacement 32768 is 4096 transfers of 8 bytes and that the twelve
bits an address offset carries hold 0 to 4095. That is loud, and it names the number, but it is a limit a
program meets at the assembler rather than a rule the language states, and a large function is not an
exotic shape - a generated program with a few thousand statements is the ordinary case for the corpus.

**What the machine settles.** A twelve-bit unsigned offset from a base register reaches 4095 transfers.
`ldr` and `str` also take a scaled immediate form with a larger reach only through a second form this
emitter does not write, and a base register held in the frame and advanced gives a second addressable
window.

**The proposal, and it is not implemented.** Either the emitter keeps a base register inside the frame
and adds an offset when a slot is past the immediate's reach, which is one `add` in front of a load the
function is already doing, or the language states the bound and the refusal becomes the rule rather
than a surprise.

**Recommendation.** State the bound in the part that describes a function's storage, and keep the
refusal, until a program in the corpus needs the larger frame: the emitter's alternative is a second
addressing rule for every slot, and a rule with two cases is where this stage keeps finding defects.
Either way the number belongs in the specification, because a program's author cannot derive it.

**What is not a question.** The refusal is not silent and it names both numbers - the displacement it
was asked for and the bits it has - so a program that meets it is told what happened.

## Q-25 — The mutation the specification names for a search one digit early

**The question.** Part 16 §575 says "the search one digit early names `-2.5` and one digit late names
`1.0`". The second half is exact: starting the count at two instead of one makes `format(1.0)` answer
`1.0`, which is the named value. The first half has no edit that produces `-2.5`. Which line does "one
digit early" mean?

**Why it may be unreachable.** Five readings were tried on `compiler/src/float_text.rs` at main
`0f0b628` - `digit(count - 1)`, the loop starting at zero, the loop ending at sixteen, the interval's
low bound dropped, and its high bound dropped - and none of them changes `-2.5`'s text. `-2.5` is exact
and short: its floor is inside the interval and its ceiling is not, so neither the digit tie-break nor
the loop's bounds reach the decision that writes it.

**The proposal.** Either name the line the sentence means, the way its other four clauses name a
value, or drop the clause. The four that hold are worth stating so a reader knows how much of the
sentence is solid: the even/odd closure inverted names `1e23`, the lower bound moved by one names
`0.30000000000000004`, one digit late names `1.0`, and the widening's case is carried by the two
binade bottoms the shared inventory holds.

**What is not a question.** This is not a claim that the formatter is wrong: it agrees with the host
anchor on 20,662 values. It is a claim about one sentence, and the sentence stays as it is until it is
answered.

## Q-26 — Part 32 §32.10 says nothing in the part exists, and three of its layers do

**The question.** Part [32](32-mobile-platform.md) §32.10 is headed "Where the implementation
stands" and answers: "Nothing in this part exists. The bootstrap compiler has no lifecycle, no
capability layer, no permission broker, no local database, no network engine, no notification
handling and no device access of any kind: a YEV program reads one source file and writes text." The
tree carries three of the seven things that paragraph names: `bootstrap/mobile/capability.yev` is the
capability seam with twelve capabilities, `bootstrap/mobile/permission.yev` is the permission broker
with its seven states, and `bootstrap/mobile/lifecycle.yev` is the lifecycle contract, with the data
policy in `bootstrap/mobile/data.yev` and the refusal path in
`bootstrap/mobile/refusal_is_not_fatal.yev` - six files, 633 lines, held by fourteen tests over
`compiler/tests/mobile_{adapter,api,capabilities,data,lifecycle,permissions}.rs`. Which sentence
should the part carry?

**What the tree holds, and what it does not.** It holds the seam, the broker, the lifecycle and the
data policy as library values and state machines, which is the contract §32.2, §32.3 and §32.5
describe; the stub adapter answers "unavailable" for every capability, because the one target this
tree builds for has none of them. It does not hold one of the eighteen interfaces of §32.7:
`docs/mobile/api.md` fixes their signatures and says in its second paragraph that it implements none
of them. And there is no local database, no network engine, no notification handling and no device
access, so four of the seven things §32.10 names are still true as written.

**The proposal.** The part's status paragraph say what exists and what does not, in those two halves:
the seam, the broker, the lifecycle and the policy are library values in `bootstrap/mobile/`, the
eighteen interfaces are fixed and unimplemented, and the device access, the database, the network and
the notifications do not exist. This file does not edit part 32: the specification's text is the
author's, and a status paragraph is his to rewrite.

**What it blocks.** Nothing yet, and that is why it is written down rather than left. A reader who
takes §32.10 at its word concludes that phase 17 has not started, and `ROADMAP.md` row 17 said exactly
that until the repair that landed beside this entry. It becomes blocking when the phase's acceptance is
read: YEV-ACC-20's reference application cannot be built on a part whose own status paragraph says its
layers are absent.

**What is not a question.** The three layers are not a mobile platform, and nothing here claims they
are: there is no adapter, no device and no application. The question is what the part's status
paragraph should say.

## How a question is closed

A question is closed when the decision is written into the part it belongs to, the
requirement it affects is updated there, and this file records the decision and the
date. A closed question stays in this file, marked closed, with the decision quoted:
the record of what was open and why it was decided is part of the specification, not a
draft artifact.

## A program's label and the runtime's labels share one namespace

`compiler/src/native.rs` gives a program function the label `yev_{name}`, and the
runtime's own routines are labelled `yev_*` by hand: `yev_alloc`, `yev_write`,
`yev_division`, `yev_overflow`, and now `yev_remainder_by_zero`. A program that
declares `fn remainder` gets `yev_remainder`, and nothing in the language or the
compiler stops it from landing on a runtime name. It was found the plain way: the
first version of the remainder stop labelled its string `yev_remainder`, a corpus
case declared `fn remainder`, and the build refused with "the object has no slot
labels for `yev_remainder`" - the debug-information reader was looking at the
program function and finding the runtime's string at the same name.

The back end was renamed rather than the rule being written down, which fixes this
instance and leaves the next one to be found the same way. Two shapes are possible
and this is a question for the specification rather than for a patch:

- a reserved prefix: a program name that would produce a label starting `yev_` is
  refused, and the runtime keeps the namespace to itself; or
- a distinct prefix for one side: the runtime's labels move to something a program
  name cannot spell, and program labels stay as they are.

The first is a rule a program can see and the second is an implementation detail,
which is why it is worth deciding rather than assuming.

## How a native back end knows what a value is

A slot holds sixty-four bits and the bits do not say what they mean. Both native back
ends answer that with a pass over the function that gives every value a type -
`types_of` in `compiler/src/native.rs`, which the AArch64 back end now calls too - and
each arm reads the type of the value it is holding: which declaration a field's index
belongs to, which enum a case name belongs to, what a value prints as, how many slots
it takes. Nothing in part 16 says a back end has to have such a pass, or what it must
answer for a value whose type the lowering left unstated, and nothing says whether a
value with no type is a refusal or a default.

The arm refuses by name today - "a case test of a value whose type is `Unit`, which is
not an enum" - because a default would make the map look complete exactly where it is
not. Two shapes are possible and this is a question for the specification rather than
for a patch:

- a rule that every value an instruction answers carries a type, so a hole is a
  compiler defect rather than a program's; or
- a rule that a back end must refuse a value whose type it cannot name, with a
  diagnostic code of its own, so the refusal is part of what the language promises.

The first is a statement about the IR and the second about the back end's obligations,
and the second is the one a program can be held to. Worth deciding before the next
construct arrives that needs the map.

## What order a map's keys and values come back in — CLOSED, 1 January 2027

`MapKeys` and `MapValues` answer a list from a map. The interpreter answers them in the order
the keys were written (`compiler/src/interp.rs`, which walks a map "in the order they were
written", part 10 §10.3), and a native back end that lays a map out as a run of key/value
slots would answer the same order only if its layout keeps that order. Nothing in part 16 says
whether a map's layout is the specification's or the back end's, and the two answers are not
the same promise:

- the spec fixes the order, so both back ends must answer the same list for the same map, and a
  corpus program comparing them holds every back end to it; or
- the order is a back-end choice, so `MapKeys` answers some order and no program may depend on
  which, and the corpus cannot compare a map's keys across back ends at all.

The first makes a wrong order a wrong answer, which is what the corpus can catch. The second
makes it a permitted difference, which means the corpus has to say so where it compares one.
Until this is decided the AArch64 back end refuses `MapKeys` and `MapValues` by name rather
than answering an order nobody has agreed to; the other six map and set instructions have no
layout here yet, which is a gap rather than a question.

**Closed, 1 January 2027.** The first answer is the specification's: part 10 §10.3 fixes the
order as the one the keys were first written in, in four places, and the interpreter keeps it -
`MapValue` holds its entries in write order with a hash index. The AArch64 back end already laid
a map out that way without saying so: `yev_map_find` scans the entries in write order and an
insert finds before it appends, so a key written twice keeps its place and takes the last value.
`MapKeys` and `MapValues` copy the entries out in index order and nothing else - no sorting, no
hash order - and `a_key_written_twice_keeps_its_place` holds the count and the order together on
both paths. The other six map and set instructions remain a gap rather than a question.

## The arms that record a value's representation, and the four that were silent

A back end that lays values out in slots keeps a second map beside the type map: what the
slot holds - a whole number, a text, a list's handle. `representation_of` in
`compiler/src/native_arm64.rs` answers it for every kind the type map has. The readers of
that map are `Copy`, `Open`, `ReadText`, `ReadBytes` and `Convert`; a value whose kind was
never recorded is refused by name when a reader reaches it, and stays silent when one does
not.

Four arms recorded only some of the kinds they could answer: a captured parameter, an
ordinary parameter, a struct's field, and a call's single-slot result. Widening all four to
`representation_of` - so every kind the type map answers has a representation and a kind it
does not is refused by name - was written, gated and measured, and it moved nothing. On
this tree the correspondence counts and the census are identical before and after
(`compared=135 refused=15 differ=0`, `reached_the_arm=150 built=135 refused=15
distinct_kinds=6`), and seven programs answer identically on both trees: a list parameter
read with `len`, a call answering a list and then indexed, a struct with a `List<Int64>`
field read through the field, a copy of each of those three, and a `File` parameter. The
reason is that no case reaches one of those four arms and then a reader of the map: every
value that reaches a reader had its kind recorded by the arm that made it.

So the four sites are a debt and not a settled question, and the patch that pays it is the
one that arrives with the case that reaches it. The only route found that would need it is
`Open` on a `File` value, and the checker closes that for a parameter, a field and a return
alike with YEV3095, because a resource stays in the scope that opened it.

The rule this leaves behind: a silent default in a representation is a wrong answer
waiting, and a widening no measurement moves is not a fix.

---

## Q-27 — Part 17 says an arena above 2 GiB fails at the link, and it does not

**What the part says.** Part 17 §17.3 (17:50-54): "`--arena-bytes 1610612736` links and runs on
this machine and `--arena-bytes 2147483648` fails at the link, because every reference to the arena
is PC-relative and reaches 2 GiB and no further."

**Why it does not hold as written.** The ceiling is real and it is the encoding's: the displacement
of `yev_arena+<bytes>(%rip)` is 32 bits, signed, so a reference past 2 GiB wraps and names an address
two gibibytes below the one it meant. What the sentence gets wrong is where that shows up. While
`yev build` shelled out to the host `ld`, the host refused the relocation
(`relocation truncated to fit: R_X86_64_PC32 against .bss`). Since `f93a4f4` it links with YEV's own
linker, which does not check the displacement: measured on this machine, `--arena-bytes 2147483648`
builds silently and the program segfaults on its first arena access. A refused build is a build
nobody ships; a segfaulting one is a build that ships.

**What this tree does in the meantime.** `docs/bootstrap/limits.md` states the corrected behaviour
and names the measurement, and the linker now refuses the relocation: `YEV6033`, carrying the
distance the reference reaches and the range a PC-relative reference has, the sentence the AArch64
`ADR` relocation beside it already used. So the failure is back at build time, which is where the
part says it is, and it names the number rather than truncating it. That is the first of the two
choices below, taken as the smaller one: it restores the refusal without deciding the part's
sentence, and the sentence still says "fails at the link", which is now true of this linker and was
not before.

**What it blocks.** Nothing in the queue. A program built with a size above the ceiling dies at
start rather than being refused, which is the failure mode the part's own rule about refusals
exists to prevent.

**What the author has to decide.** Whether part 17 keeps the link-time claim as the behaviour to
restore (YEV's linker refuses the relocation, and the sentence stands, which is what the tree now
does) or whether the ceiling becomes a compiler check that refuses a size before the linker sees it,
in which case the sentence is rewritten to name the build rather than the link. Both are defensible;
they are different pieces of work, and the second is still open. One thing the part's sentence does
not carry either way: the edge is the program's, not a byte count's, because what has to fit is the
distance from the instruction that names the arena to the arena's end. A program with more text in
front of it reaches the edge at a smaller arena, so no single number is "the ceiling".

## Q-28 — The fixed point cannot be honest while Stage 0 assembles the binary

**What the roadmap says.** Stage 13's items (5) to (7) are the fixed point, the conformance suite run
by the Stage-2 binary, and the clean rebuild. Item (4) is "the lowering and the back end in YEV",
which is built, and which emits YMA text - the form `yev lower` writes.

**What the tree does.** Stage 1 is five YEV programs, 10,737 lines, each a pass over a form:
`bootstrap/src/lexer.yev` reads a source file's bytes, and the parser, resolver, checker and lowering
each read a text file written by Stage 0. The assembler and the linker are Rust - `aarch64.rs` 1,292
lines, `elf.rs` 1,489, `linker.rs` 1,293 - so a Stage-1 binary is produced by running Stage 0's tools
over Stage 1's YMA.

**Why that cannot carry the claim.** "Stage 1 builds the compiler, the result builds it again, and the
two binaries are byte-identical" is a statement about YEV only if every step in it is YEV. While the
assembler and the linker are Stage 0's, the byte-identical claim is a statement about those tools
being deterministic, not about YEV being able to build itself - and the second is what the stage is
for.

**What this tree would do.** Write the assembler and the linker in YEV, and define the fixed point
over a chain with no Rust in it: Stage 1 emits YMA, YEV assembles and links it, Stage 2 does the same,
and the two binaries are compared byte for byte. That is a piece of work of its own, with its own
measurement, and it comes before the fixed point rather than after it.

**What it blocks.** Item (5), and through it items (6) and (7). The driver that joins the five passes
into one program does not wait on this: it can be built and measured against `yev lower` on the same
source while the assembler question is open.

**What the author has to decide.** Whether the fixed point is defined over a YEV-only chain, which
means an assembler and a linker in YEV as part of this stage, or over YMA text with Stage 0 finishing
the job, which is cheaper and proves something weaker that should then be named in the record as what
it is. Two things the record needs either way: which compiler built each binary and from which tree,
so the fixed point shows the YEV compiler ran rather than two files that happen to match; and, for the
driver, whether the passes keep their text forms in memory - a representation change in five programs
- or shell out to each other, which is not a fixed point.

## Q-29 — A module cannot hold a table, so a compiler written as modules keeps every table in a function

**What the rule says.** A module is declarations. A `let` or a `const` at the top level of one is
`YEV2040`, and so is a statement: only the entry module of a project runs, and the others are read for
what they declare. This is the rule the compiler applies today, measured on the tree that added the
bootstrap project: `let m: Int64 = f(3);` written at the top of a module beside the entry is refused
with `YEV2040`, naming the module and the line, while the same line in the entry runs.

**What the tree does because of it.** The bootstrap lexer's four Unicode tables - 775 and 775
alphabetic ranges, 148 and 148 numeric ones, 923 pairs - are written inside `pub fn lex` rather than
beside it, and the parser's alphabet is `fn alphabet()` rather than a `let`. `tools/unicode/gen.py`
writes the tables into the function and checks them there. Both are a consequence of the rule and
neither is a shape anyone chose: a table that could sit beside the functions that read it would sit
there.

**What that costs.** A table inside a function is built when the function is called, so `lex` builds
923 pairs of ranges on every call and `alphabet()` builds a 95-byte text on every call. That is
nothing for the bootstrap as it runs today, which calls each pass once per program, and it is not
nothing for the compiler this is meant to become: a driver that lexes a file per module, or a checker
that asks for a table per type, rebuilds the same literal every time. The second cost is the source's
shape: a 775-entry literal indented inside a function reads as code rather than as data, and a module
that is mostly tables has no way to say so.

**Two options.** (1) Keep the rule and keep the tables inside functions, as the tree does now, and
accept that a compiler written as modules builds its tables per call or behind an accessor that
builds them per call. (2) Let a module hold `let` and `const` declarations as declarations rather
than statements - not run at start, but built where they are used or once on first use - with the
checker and the lowering carrying them, and with the rule for when one is built written down before
it is implemented. Option 2 is a language change and reaches every back end; option 1 is the tree as
it stands.

**What the author has to decide.** Whether a module may hold a table. Nothing in this question
changes the rule as it is: the tables are inside the functions, the bootstrap builds, and the
conversion is measured on what it is. This is filed so the consequence is written down where the
language's own questions live rather than only in a commit message, and the decision is the author's.

## Q-30 — A byte sink takes a `List<Int64>`, so writing a file costs eight bytes of arena a byte

**What the rule says.** `write_bytes(handle: File, bytes: List<Int64>) -> Unit` writes bytes, which are
whole numbers 0 to 255, and refuses anything else by name (`YEV3173` at the call, `YEV4079` and
`YEV5044` at run time, `YEV4082` for the tables). A list is a run of slots at eight bytes an element
and the arena is never reclaimed, so writing `n` bytes through this sink costs `8n` bytes of arena
whatever the size of the chunks: a chunk list cannot be reused, because the language has no
assignment into a list, and the previous chunk's slots are gone for good.

**What the tree does because of it.** The object writer this stage is building writes a relocatable
object of 1,456,368 bytes for the bootstrap project (measured: `/tmp/bo/boot.o`, 3,460 YEV lines of
source). Through this sink that is a floor of 11,650,944 bytes of arena, and about 13.1 MB with the
sections held as texts beside it. The writer streams - it holds one section at a time and writes in
4,096-byte runs - so the largest single write is 4,096 bytes and the live set is small, and the total
is not: streaming bounds what is held, not what is spent.

**What a text-shaped sink would cost.** A text is bytes at a byte each, so a sink that wrote a text's
bytes would cost `n` instead of `8n`: the same object would need about 1.5 MB rather than 13.1 MB,
and the peak would stop being a property of the writer. The language cannot build such a text today:
there is no byte-to-text builtin (`text_byte` reads one byte out of a text, and nothing puts one in),
and a text built by joining one-byte pieces would cost the pieces plus the joins.

**Two options.** (1) Keep the sink as it is and accept `8n`: the arena is a flag, `--arena-bytes`
takes 268,435,456 in the limits document, and 13.1 MB is nothing against it - which is what the
object writer does today, and the number is recorded where the writer lives. (2) Add a way to build a
text's bytes - a `text_from_bytes(List<Int64>) -> String` beside `text_byte`, or a sink that takes a
text - with the rule for what a text may hold written down before it is implemented, since a text is
UTF-8 to everything that reads one. Option 2 is a language change and reaches the checker, the
interpreter and both back ends; option 1 is the tree as it stands.

## Q-31 — A list is built by copying it, so building one costs the square of its length

**What the rule says.** Part 07 §7.2: `push(items, item)` answers a new `List<T>`, "a value operation,
not a mutation", and "building a collection in a loop with `push` copies the list on each turn, and
that cost is the honest price of value semantics until cursors and borrows arrive". Part 11 §11.2
makes a list `Copyable` for the same reason. So a list of `n` elements built by pushing costs
`1 + 2 + ... + n` slots, and part 16 §16.5 says the slots come from a fixed arena with nothing ever
freed, so none of the copies is reclaimed.

**What that costs, measured.** The object writer of phase 13, on the tree that added its first slice:
the empty program's object is 1,000 bytes and, built as one list, costs about four megabytes of arena
and stops with `YEV5029` at the default. The bootstrap program's object is 1,456,368 bytes; at eight
bytes a slot and quadratic in the length, that list cannot be built in any arena. The writer was
reshaped to write a run at a time - a header, a symbol, a section header - and the largest list it
holds is 64 bytes (`docs/bootstrap/object.md`).

**What that costs, measured again on the tree that first wrote the numbers `YEV5029` reports.** The
numbers below are probes of the runtime, not of the language, and they are here because the shape of
the cost turned out to be narrower than the rule above states. A probe of 200,000 `push` calls on an
integer list, with the arena varied:

- when the list is the only reference, the run completes at a 16 MB arena, and at 64 MB, 268 MB and
  1 GB;
- when a second reference to the list is live before each push, the run does not complete at 16 MB,
  64 MB, 268 MB or 1 GB, and at each size it stops with `YEV5029` having used the whole arena.

So the square is paid when the list is shared at the push, and not when it is not. The write path
itself is linear and not part of this: the same one-megabyte write costs 32.0 bytes of arena per byte
written at 1 MB, 4 MB, 16 MB, 64 MB, 268 MB and 512 MB, and 11.0 per byte when the bytes are written
eight at a time, both ratios unmoved by the arena's size.

The object writer pays it through its own lists rather than through the bytes it writes: over the
bootstrap's 27,426 lines it stops at 613,624 bytes of object with a 64 MB arena, at 615,184 with
128 MB, and at 995,896 with 201 MB, 268 MB, 536 MB and 1 GB, using the whole arena each time, which is
the curve a copy proportional to the list produces and not one a cost per byte produces. Stubbing the
writer's name lookup so it returns without scanning the list moved the stop not at all (995,896 bytes
of object, 268,420,256 of 268,435,456 against 268,419,312), so the lookup is not where it is paid.

**The second shape, and the distinction that goes with it.** The same square is paid by a builder
that takes a list as an accumulator and appends to it: the parameter is a second reference for the
whole call, so every `push` copies. The object writer had one, `bytes_of(out, text)`, and its callers
passed a fresh `[]` every time, so the parameter bought nothing. Measured on the writer over the
bootstrap's 27,426 lines, with that one function changed to build its own list: the object reaches
1,445,999 bytes at a 268 MB arena instead of 995,896, the failed request falls from 47,200 bytes to
50, and the run completes at 366 MB where it previously needed more than a gigabyte. The function's
text is the 449,160-byte string table.

The distinction matters more than the rule. The same writer has a second builder of the same shape,
`section_header`, whose text is a sixty-four-byte section header: with its accumulator removed the
arena it needs is unchanged to the megabyte, both variants first completing at 366 MB. So the
accumulator is not wrong; it is wrong for a text whose length grows with the program. Appending a
handful of bytes to a run already built is what it is for, and the cost of doing that is a few
kilobytes once.

**The three questions this leaves the design's author.** Is the square the intended cost of a value
list even when the list is the only reference? Is the uniqueness the runtime already uses meant to
cover a program that fills several lists in one loop, or is that shape outside what it can see? And
does the language need a way for a program to say that a list is its own to grow, before phase 15's
allocator arrives? The writer is the first program large enough to pay it, and every later bootstrap
program that builds a list will pay it the same way.

**Why this is a question rather than a defect.** The specification already says the cost is real and
already names its owner: part 16 §16.5 calls the arena "a stated stopgap with an owner", and phase 15
is where a real allocator replaces it. What the specification does not say is what the bootstrap,
which is phase 13 and runs before phase 15, is supposed to do about it. Every program in the bootstrap
that builds a list - the lexer's tokens, the parser's nodes, the encoder's bytes, the object writer's
sections - pays this cost, and each one has to be shaped around it by hand.

**Two options.** (1) Keep `push` as it is and shape the bootstrap around it: every builder writes in
runs, and the arena a bootstrap program needs is bounded by the largest run rather than by what it
builds. That is what the object writer does now, and it is a rule every later bootstrap program has to
keep without a guard that would catch a breach. (2) Bring part of phase 15 forward - a builder that
appends in place, or reclamation of the copies a `push` leaves - so a bootstrap program can build a
list the way the source says it can. Option 2 is a language or runtime change with an owner already
named; option 1 is the tree as it stands.
