# 31 — Technical independence and the native toolchain

**Status:** normative. **Merged from:** Draft §31, §31.1–§31.13.

This chapter is the 0.2 addition, and it takes precedence over any earlier wording in
the specification that suggests an LLVM back end is mandatory or a permanent part of
YEV's identity.

## 31.1 The binding decision on independence

**YEV-IND-01.** YEV MUST be an independent language in its rules, its semantics, its
type system, its interfaces, its libraries and its tools.
**YEV-IND-02.** YEV MUST NOT be a mere alternative syntax for C++, Rust, Kotlin or
Swift, and MUST NOT require the application developer to write the product's logic in
another language. The developer writes the source files with the `.yev` extension,
in the approved YEV rules.

Independence means owning the specifications and the implementation components this
document defines. It does not mean reinventing the operating system, the processor,
the standard file formats or the signing protocols. Every native language interacts
with the processor architecture, the system interfaces and the distribution
constraints, so YEV separates the independence of the language and its toolchain
from the mandatory compatibility with the operating systems it targets.

| Scope | What YEV owns | What remains an explicit external integration |
| --- | --- | --- |
| Language | The rules, semantics, type system, imports, modules, errors, concurrency, and the declarative interface. | The processor and operating-system specifications that define the target environment. |
| Compiler | The front end, YIR, the analysis, the optimisation, and the YEV Native Backend. | A host tool may be used temporarily during the bootstrap only. |
| Build chain | YEV Assembler, YEV Linker, YEV Build and the YEV Package Manager. | Signing and publishing tools that the platform's SDK imposes, such as Apple's official toolchain. |
| Runtime | YEV Core, the runtime, memory, tasks and the fundamental libraries. | The operating-system kernel, the device drivers and the system services. |
| System interfaces | Unified YEV interfaces, documented bindings and a platform bridge. | Android and Apple services and native system libraries that the platform provides. |
| Debugging | YEV Debugger, YDI, and a unified diagnostics interface. | Optional converters to platform tools when debugging system components requires them. |

## 31.2 The YEV Native Backend

**YEV-IND-03.** The YEV Native Backend MUST be the final targeted path for generating
machine code. A stable YEV specification MUST NOT depend on LLVM IR or on another
language's compiler.
**YEV-IND-04.** The back end receives the verified and optimised YIR, then turns it
into the target architecture's instructions and the appropriate object files.
**YEV-IND-05.** The generated program's semantics MUST match YEV's semantics, and the
optimisation results MUST be verifiable by conformance tests.

The back end's structure is made of specific units: target description; instruction
selection; legalisation of unsupported operations; register allocation; stack-frame
construction; instruction scheduling; machine encoding; relocation creation; and the
production of unwind tables and debug information. SIMD, vectorisation and
processor-specific features MAY be added after verification tests for each target.

| Architecture or target | Proposed priority order | Implementation notes |
| --- | --- | --- |
| AArch64 / ARM64 | First priority for modern phone applications. | Cover the Android and Apple targets according to each platform's ABI and SDK. |
| x86-64 | The host target and development tools, then desktop and servers. | The calling convention and the target system model MUST be fixed. |
| ARMv7 32-bit | A later compatibility target, where there is a real need. | Subject to NDK support, devices and platform policy. |
| WebAssembly | A separate back end for the web and isolated environments. | Uses a declared memory model and host interfaces. |
| Additional architectures | Added through an independent Target RFC. | No target is declared supported before its tests and documentation are complete. |

**YEV-IND-06.** The back end MUST NOT confuse the architecture with the operating
system and the ABI. The architecture fixes the instruction set, while the ABI fixes
the calling rules, the type layout and the accepted binary files.
**YEV-IND-07.** Every build MUST carry a complete target identity including the
architecture, the system, the ABI and the SDK version where one is required.

## 31.3 The YEV Assembler and YEV Machine Assembly

YEV offers a native assembler called the YEV Assembler and a documented low-level
syntax called YEV Machine Assembly (YMA). Its purpose is to support writing precise
low-level parts, testing the back end, building systems tools and inspecting the
compiler's output.

**YEV-IND-08.** YMA MUST NOT be used as a substitute for the high-level language in
ordinary application development.

- **YEV-IND-09.** Every instruction MUST be tied to a known architecture and ISA
  version, with verification of register names, operand types, alignment and
  constraints.
- **YEV-IND-10.** The assembler MUST support local and global symbols, labels,
  constants, directives, symbol references and relocation data.
- **YEV-IND-11.** It MUST reject instructions that are invalid for the target instead
  of producing an untrustworthy object file.
- **YEV-IND-12.** It MUST emit native object files compatible with the target, or
  documented internal intermediate outputs.
- **YEV-IND-13.** The ecosystem MUST provide a disassembler to display the
  instructions and symbols and compare them with the back end's output.

### The shape of YMA

A YMA file is a sequence of lines. A line is a label, a directive, or an instruction, and a comment
runs from `//` to the end of the line. A label is a name and a colon. A directive begins with a dot.
An instruction is a mnemonic and its operands, separated by commas.

```text
// the entry of a compiled program
.text
.globl yev_main
yev_main:
    push rbp
    mov rbp, rsp
    sub rsp, 16
    mov rax, 4609434218613702656
    mov [rbp-8], rax
    mov rdi, [rbp-8]
    call yev_print_float
    xor eax, eax
    pop rbp
    ret
```

Five decisions give the text its shape, and each is a decision rather than a habit carried over
from another assembler.

**Operands are written in the order the manual writes them**, the destination first. Part 31 §31.2
makes the architecture's manual the reference for what an instruction means, so the text reads in
the order the manual writes it, and a reader comparing the two does not reverse them in their head.

**An operand's class is readable from its spelling.** A register is a name without a sigil (`rax`,
`eax`, `al`, `xmm0`), an immediate is a bare number (`-16`, `0x10`), a name is a symbol (`yev_main`),
and a memory operand is bracketed: `[rbp-16]`, `[rip+yev_depth]`, `[rax+rdx*8+8]`. There is no
prefix that turns a number into an immediate and none that turns a name into a register, because the
three are already distinct and a sigil is a second way to say what the spelling says.

**One width per branch, and it is the near width.** An assembler that picks a short branch when the
target is close writes different bytes for the same text, so two builds of one program can differ
only in how far apart its code fell. YMA fixes the branch width, so the same text is the same bytes,
which is what makes an object comparable byte for byte (§31.6).

**A label is a name or a number.** `1:` defines a numeric label and `1f` and `1b` refer to the next
and the previous one, which is what the back end writes for a target that lives for a few
instructions; a name invented per branch would only make the text longer.

**The instruction set is exactly the set the back end emits.** The table in `compiler/src/yma.rs`
lists every form the back end writes, with the operand kinds it takes and what its encoding costs,
and a test compares the two sets in both directions: a mnemonic the back end gains and the table
lacks is a break, and a mnemonic the table accepts and the back end never writes is surface that
will be wrong later. That test is
`the_assembler_accepts_exactly_the_mnemonics_the_back_end_emits`.

**The length of an instruction is a function of its operands, not a constant per mnemonic.** A
displacement of zero, one byte or four, an index register that needs a SIB byte, an immediate that
fits in one byte, a 64-bit move of a value that does not fit in four, and the accumulator's form
without a ModRM byte all change the count, so the table carries a form and a rule rather than a
number. The accumulator is why the rule is written over the operands and not over their classes:
`add rax, 0x1234` is six bytes where the general form is seven, and `add al, 0x12` is two, and a
rule that knew only the shapes the corpus happens to contain would go red on the first correct
encoding of either.

The one-byte immediate form is chosen by the machine's question and not by the value's size: it
writes a byte and extends it, so `add eax, 0xffffffff` takes it, because extending `0xff` back gives
`0xffffffff`, while `add eax, 0xffffff7f` does not, because extending `0x7f` gives `127`. The
boundary is exact and measured, and the accumulator form is only shorter when the general form would
have carried four bytes, which is why `add eax, -1` is three bytes and not the five-byte
accumulator form.

The rule is measured rather than asserted. `every_instruction_the_back_end_emits_parses_and_costs_what_the_host_says`
takes every distinct instruction line the back end produced over the conformance corpus, parses it
as YMA, and compares the length the table gives with the bytes the host assembler gives the same
instruction; `compiler/tests/yma-lengths.txt` is the measured side, one line per instruction with
the byte count the host assembler produced for it, and `tools/yma-lengths.sh` regenerates that file
from the emitter so the numbers can be re-measured after a change to it rather than taken on trust. The file holds every distinct line, and the
branches are in it: a line whose operand is a label cannot be assembled alone, so the generator
substitutes the symbol and leaves it undefined, and the assembler emits the near form with a
relocation against it. That is the count YMA fixes, and it is the stronger method of the two
available: a target placed at a fixed distance answers only for that distance, while an undefined
symbol has no distance to be wrong about. The near-width decision above is held by those lines and
by nothing else: change the branch forms to the one-byte immediate and the comparison fails at three
hundred and fifty-five of the lines.

A shape the corpus does not contain but the rule covers is measured at the host directly rather
than recorded: `the_length_rule_knows_the_forms_the_corpus_does_not_contain` assembles the
accumulator forms and the 32-bit `imul` with `as` while the test runs and compares the bytes, so a
rule that covers a shape nobody emits yet is still held to the machine.

An instruction outside the table, or one whose operands do not fit any of its forms, is refused
where it is written, with the line and the mnemonic named, rather than encoded into an object nobody
should trust (YEV-IND-09, YEV-IND-11). An immediate wider than the form takes is refused the same
way and for the same reason: the encoder would truncate it, and a truncated operand is a written
value ignored.

The width is counted in bytes and not in sign, because the machine writes bytes: a byte takes `0x80`
and `-128` alike, and four bytes in a 32-bit destination take the whole 32-bit range in either
spelling. Into a 64-bit destination the machine sign-extends what it writes, so a four-byte
immediate there takes the signed range and no more: `mov rax, 0xffffffff` is refused rather than
written as the `-1` it would become, and a value that needs all eight bytes takes the ten-byte form
that carries them. The refusals are `YEV6001` to `YEV6006`, and each one has a case that names it.

## 31.4 The YEV Linker

**YEV-IND-14.** The YEV Linker MUST be responsible for collecting object files and
libraries, resolving symbols, applying relocations, removing unused parts where that
is safe, creating the load and symbol tables and the unwind information, and producing
executables, frameworks or shared libraries.
**YEV-IND-15.** It MUST support static and dynamic linking according to the target's
rules, with error messages that show the source of a conflicting or missing symbol.
**YEV-IND-16.** It MUST detect an ABI difference, an ABI version difference or a type
layout difference between object files before producing the final file.
**YEV-IND-17.** It MUST provide link maps and a report of the symbols, dependencies,
size and file sources.
**YEV-IND-18.** It MUST support incremental linking and caching, with file integrity
protection and matching build settings.
**YEV-IND-19.** It MUST provide a strict verification mode that rejects undefined
symbols, hidden dependencies and conflicting definitions of public symbols.
**YEV-IND-20.** A platform MAY impose its own linker or a final signing step; that
does not remove YEV's ownership of the linking interface or of object-file
production.

## 31.5 The YEV ABI

**YEV-IND-21.** YEV MUST define its own binary standard, the YEV ABI, and MUST
separate the internal ABI, which may change during development, from the stable
public ABI that published libraries and packages cross.
**YEV-IND-22.** An ABI version MUST be issued independently of the language version
and the compiler version, with a declared compatibility policy and binary tests
between versions.

| ABI element | What must be defined |
| --- | --- |
| Calling convention | Passing arguments and return values, preserved registers, the stack, call alignment, and calls to functions with variable arguments. |
| Data layout | Type sizes and alignment, field order, the representation of `enum`, `bool`, optional values and composite types. |
| Ownership boundary | The rules for transferring ownership, copying and releasing, and who releases memory across library boundaries. |
| Symbols and mangling | Symbol naming, demangling or encoding, visibility, versions, and the export of stable public interfaces. |
| Exceptions and errors | How errors and exceptions cross boundaries, and what is prevented from crossing into an ABI that does not support it. |
| Async boundary | The representation of tasks, futures and asynchronous calls when crossing a module or library boundary. |
| Runtime and unwinding | Unwinding behaviour, cleanup, TLS, stack maps, and exception and debug information. |
| Versioning | Backward-compatibility rules, ABI breaks, dependency version checking, and the migration policy. |

**YEV-IND-23.** YEV MUST support separate compatibility interfaces with the C ABI and
with the platforms' official interfaces. It MUST NOT claim a single universal ABI
that suits every system. Each target has its own calling convention, data layout and
binary files.

## 31.6 Object formats

**YEV-IND-24.** YEV MUST use the binary formats compatible with the system loader and
the official tools when building platform applications. Owning a YEV linker does not
mean inventing an executable format that ignores what the system accepts; it means
owning the linking logic, the verification and the production of the required
formats.

An internal intermediate container MAY be defined for caching purposes, but it MUST
NOT replace the final file format the platform requires.

| Platform | Expected object or executable format | The YEV rule |
| --- | --- | --- |
| Android and Linux | ELF according to the target ABI. | Produce native files compatible with the ABI, the NDK and the application requirements. |
| macOS and iOS | Mach-O and approved Apple components. | Produce native components, then complete the build and signing through Apple's official path. |
| Windows | PE/COFF. | Fix the Windows calling convention, the link files, the resources and the signing. |
| Web | WebAssembly. | Produce a WASM module compatible with the target specification and the host interfaces. |

## 31.7 The YEV Debugger and YDI

**YEV-IND-25.** YEV MUST own an independent debugger, the YEV Debugger, and a native
debug information format, YDI.
**YEV-IND-26.** YDI MUST link file names, lines, scopes, variables, types, symbols,
instruction locations and task information.
**YEV-IND-27.** The ecosystem MUST provide a unified display engine, even where some
systems use a converter to an available native protocol or debugger.

- Programmatic breakpoints and memory watchpoints, with step-by-step execution and
  function entry and exit.
- Display of the call stack, local variables, fields, global values and symbols.
- Display of memory ownership, borrows, lifetimes and resource handles, where the
  build information allows it.
- Tracing of asynchronous tasks, channels, isolates, parent tasks and cancellation
  relationships.
- Reading crash dumps, fault reports and build logs, and linking them to the source
  version and symbols.
- Local, remote, emulator and real-device debugging, with permissions that prevent
  unauthorised access.

**YEV-IND-28.** YDI MAY offer exporters to standard debug formats to increase
compatibility with system tools, while YDI remains the language's reference model.
Well-known debug standards such as DWARF are used as a compatibility format between
tools, not as a definition of YEV's semantics.

## 31.8 Bootstrap and self-hosting

The first YEV compiler does not have to be written in YEV; that is impossible before a
first compiler exists. The plan is staged: bootstrap, then self-hosting once the
language can safely carry the compiler's components and tools. This is not a
permanent dependency on the host language, but a founding method that can be reduced
and removed from the release build chain.

| Stage | Description | Acceptance criterion |
| --- | --- | --- |
| Stage 0 — Bootstrap compiler | A first implementation of the analyser and compiler in an available host environment, or a transitional back end, with the YEV specification fixed. | A set of test programs is built and produces correct, repeatable outputs. |
| Stage 1 — YEV compiler in YEV | Writing the compiler's core parts in YEV, within a stable language subset. | Stage 0 can translate the compiler source written in YEV. |
| Stage 2 — Self build | Using Stage 1 to build a new compiler from the same YEV source. | The conformance and compatibility tests pass with no semantic differences. |
| Stage 3 — Reproducible bootstrap | Rebuilding in a clean environment, verifying the outputs and documenting the trust chain. | A reproducible build with a statement of Stage 0's tools and their fingerprints. |
| Stage 4 — Stable native toolchain | Adopting the YEV Native Backend, the YEV Linker and the YEV Assembler in the stable path. | No other language's back end is needed to produce stable YEV programs on the declared targets. |

**YEV-IND-29.** The Stage 0 source, its tools, its versions and its fingerprints MUST
be kept in the build records, and every transition between stages MUST be documented.
**YEV-IND-30.** The compiler MUST NOT be declared fully self-hosted before it
translates its own source, rebuilds itself successfully, passes the conformance tests
and passes a supply-chain security review.

## 31.9 Integration with Android and Apple without losing independence

Android and iOS are existing platforms with defined ABIs, SDKs, loading, signing and
distribution methods. YEV supports producing native code and the appropriate bridges,
but it does not replace the platform tools that the distribution process requires.
Android's documentation makes clear that the ABI includes the processor instructions,
the calling conventions, the data layout and the file format; Apple documents the
Xcode toolchain and the build and signing commands. Each target MUST therefore be
tested with its official tools instead of assuming that one back end exempts the
project from those requirements.

**YEV-IND-31.** On iOS, YEV's output MUST be includable in an Xcode project and in the
approved build and signing flow, and MUST comply with the SDK interfaces and the
distribution policies.
**YEV-IND-32.** On Android, YEV MUST produce native files compatible with the targeted
ABIs and link them with the application package, its resources and its permission
manifest.
**YEV-IND-33.** Neither of those requirements means the application is written in
another language. It means YEV works inside the platform's official contract.

## 31.10 The precedence rule

**YEV-IND-34.** This chapter's policy takes precedence over any earlier wording that
suggests the LLVM back end is mandatory or a permanent part of YEV's identity. LLVM
remains an engineering reference or an optional transitional tool in the bootstrap and
the tests only. The YEV Native Backend, the YEV Linker, the YEV Assembler, the YEV ABI
and the YEV Debugger become official targeted components of the ecosystem.

## 31.11 Where the implementation stands

Nothing in this chapter is implemented. The bootstrap compiler has no back end, no
assembler, no linker, no ABI and no debugger: it walks the syntax tree. The bootstrap
stages above are Phases 11, 12 and 13 in [../ROADMAP.md](../../ROADMAP.md), and the
acceptance criteria in part [27](27-milestones-and-acceptance.md) are the test that
says each one is done.
