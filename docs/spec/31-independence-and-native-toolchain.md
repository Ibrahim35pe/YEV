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
