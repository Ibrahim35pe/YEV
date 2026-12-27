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

The cost of that decision is paid in size and it is stated rather than hidden, because the same text
is the same bytes wherever its code falls. Measured on x86_64 GNU/Linux with GNU binutils 2.38, over
the conformance corpus: the case whose `.text` grows most is `float_arithmetic_and_comparisons.yev`,
6,921 bytes in the YEV assembler's object against 6,328 in the host's, 593 bytes longer over 1,550
instructions. All 593 are branch bytes: the case holds 190 branches, which cost 1,059 bytes here
against the host's 466, and no other instruction differs in length. The host is free to choose the
short form because it knows the distance; this assembler writes the near form because the same text
must be the same bytes, and a program that moves its code does not change its object.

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

### The encoder

The encoder turns a parsed line into bytes, and it is the same function that answers how long the
line is: `Instruction::length` is the encoder's answer, so a length and an encoding cannot drift
apart. The table carries, for each form, the opcode's own bytes and a shape that says where the
operands go, because where they go is the architecture's answer and not a convention of this text:
the integer operations read their destination out of the r/m field and the SSE operations read it out
of the register field, so `add rax, rsi` and `addsd xmm0, xmm1` put their two operands in opposite
fields although both lines are written destination first. A form whose second operand is an immediate
carries the operation's group number in the register field, and the machine's own numbering decides
the rest: the immediate forms are three opcodes (`80`, `81`, `83`) and which one is written is the
width of the immediate, a shift by one is `d1` and not `c1` with no immediate byte, and the
accumulator's form is four above the general one.

Four facts about the bytes are worth writing down because a reader who assumes otherwise writes a
different instruction than the text says:

- a legacy prefix comes before REX, so `cvttsd2si` is `f2 48 0f 2c` and not `48 f2 0f 2c`, which the
  machine reads as the 32-bit conversion because a REX that does not immediately precede the opcode
  is ignored;
- a memory operand's displacement is one byte when it fits and four when it does not, except that
  `rbp` and `r13` have no form without one, and a stack-pointer base or an index needs a SIB byte;
- `rsp` is not an index register: the field that would name it is the one that means no index at all;
- a field that names a symbol is zero and the displacement belongs to the relocation's addend, so the
  name is added once when the linker runs and not twice.

The encoder's claim is not that a length is right, which the length table measures, but that the
bytes are: `every_instruction_the_back_end_emits_encodes_to_the_bytes_the_host_writes` encodes the
same 1,451 distinct instruction lines the back end produces on the corpus and compares the whole run
with the bytes the host assembler writes for them in one section. It is a stronger question than the
length: an opcode with its register field in the wrong place, a REX bit on the wrong operand or a
displacement at the wrong width all keep the count and change the instruction.

### The object file

An object this assembler writes is an ELF64 relocatable for `x86_64-unknown-linux-gnu`, and what it
carries is the platform's, not YEV's, because the acceptance is that a linker which has never heard of
YEV can read it (YEV-IND-12, YEV-IND-24). The fields, and why each one is there:

| Field | What this assembler writes, and why |
| --- | --- |
| `e_ident`, `e_type`, `e_machine` | 64-bit, little-endian, version 1; `ET_REL`, `EM_X86_64`. A relocatable object is loaded nowhere, so `e_entry` and the program headers are zero. |
| Sections | `.text`, `.rodata`, `.data`, `.bss`, and any `.section` the text names — the back end's debug profile puts its runtime in `.text.yev_runtime` so a line sequence can end at the program's last instruction. `.text` is allocated and executable, `.rodata` allocated, `.data` allocated and writable, `.bss` allocated, writable and `SHT_NOBITS`, which is why it occupies no bytes in the file. |
| Symbol table | The empty entry, then one `STT_SECTION` symbol per section, then the local names, then the global ones, with `sh_info` naming the first global. The section symbols are what a reference to a local label points at: a numeric label is a place in a section, not a name, so it becomes the section symbol plus the place in the addend. |
| Relocations | One `SHT_RELA` section per section that has any, with the target's own types: `R_X86_64_PC32` for a `[rip+name]` operand and for a frame's initial location, `R_X86_64_PLT32` for a call or a branch, `R_X86_64_64` for a `.quad name`. The addend is the field's own convention: a PC-relative field subtracts the four bytes it occupies, and a name's displacement belongs there rather than in the field. |
| String tables | `.strtab` for the symbol names and `.shstrtab` for the section names, each starting with the empty string that offset zero means. |
| `.eh_frame` | One CIE and one FDE per frame the text described. The CIE says the frame address is the stack pointer plus eight and that the return address sits eight bytes below it; each FDE names its function with a PC-relative pointer the linker fills in, its length, and the CFI instructions the `.cfi_*` directives wrote. |

The directives the assembler reads are the ones the back end emits: `.text`, `.rodata`, `.data`,
`.bss`, `.section`, `.globl`, `.ascii`, `.byte`, `.quad`, `.space`, and the `.cfi_*` set. The four
section names stand for the sections the object always carries, so a text that says `.rodata` reads
the way it reads after `.text`; a section with any other name is named by `.section`, with its flags
and its type. `.file` and `.loc`
are read so that a debug text is a text this assembler understands, and an object built from one
carries no `.debug_line` yet: the line table is the increment that writes the debug information, and
saying so here is the difference between a limitation stated and a construct dropped.

The claim is not that a section exists. `the_hosts_reader_decodes_the_object` requires `readelf` to
decode the header, the sections, the symbols and the relocations; `the_hosts_linker_links_it_and_the_program_runs`
requires `ld` to link it and the linked program to answer what its `.rodata` holds;
`the_frames_are_the_frames_the_host_describes_for_the_same_text` links the YEV object and the host's
object for one text and compares the rows `readelf --debug-dump=frames-interp` prints for both, so a
frame described at the wrong address or with a register in the wrong slot fails where it is wrong.
Each refusal has a case that names it, and each case was watched failing before the refusal was
trusted.

## 31.4 The YEV Linker

**YEV-IND-14.** The YEV Linker MUST be responsible for collecting object files and
libraries, resolving symbols, applying relocations, removing unused parts where that
is safe, creating the load and symbol tables and the unwind information, and producing
executables, frameworks or shared libraries.
**The executable's layout.** The linker writes an ELF64 executable for
`x86_64-unknown-linux-gnu`, and the layout is fixed so that the acceptance sentence can be checked
against it rather than described after the fact. The file is loaded at `0x400000`, the target's
conventional base and the one the host's linker uses, and the sections are placed from there in
ascending address order, in an order the linker chooses and that is a function of the inputs it was
given - permission first, then the object, then the section inside it - so that the same inputs
produce the same file; ascending here is the result of that order, not a sort by the sections' own
addresses. The segments are made by permission, not one segment for the whole file:
headers read-only, the executable sections read and execute, the read-only data read, the writable
sections read and write. One segment carrying every section would be readable, writable and
executable at once, which breaks write-xor-execute, makes the host's own tools warn about the file,
and is refused by hardened kernels. The entry point is the address of the symbol `_start`, and a
program that does not define `_start` is refused by name (`YEV6020`) rather than linked with an entry
of zero: the kernel would jump to address zero, which looks like a compiler bug rather than a link
error, and the undefined-name refusal cannot catch it because nothing has to refer to `_start` for a
program to be written. The file carries a `PT_GNU_STACK` segment marked readable and writable and not
executable. The host's linker emits no such segment, which on x86-64 Linux means an executable stack;
this linker chooses the non-executable stack deliberately, because nothing the back end emits
executes from the stack, and the host's silence is a default rather than a decision.

**The object format's version.** An object states the version of the format it is written in, in a
`.note.yev` note: owner `YEV`, type 1, and a four-byte little-endian descriptor holding the version,
which is 1 today. The note is not allocated - it describes the file and does not live in memory - so
it falls into no segment and moves no address. The version is the object format's and not the
compiler's: it changes when the layout of what is written changes, and not when the language or the
back end changes. The linker checks the note before it reads anything else, so an object of another
version is refused by its version rather than by a parse failure three steps in, and the three
refusals - no note at all, a note owned by someone else, a version word that is not the one this
linker writes - are separate sentences, because an object that does not say which version it is, a
note that is not a version note and a version that is wrong are three different things to report.
The linker also records the version on the object it read and refuses to link an object it cannot
date, so the question cannot be skipped by a caller that reads the bytes itself.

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
**What this linker reads, and what it refuses.** The linker reads ELF64 relocatable objects for
`x86_64-unknown-linux-gnu`: the header, the section headers, the symbol table and every `SHT_RELA`
section. A file whose class, byte order, type or machine is not the target's, or whose section
headers are not where its header says they are, is refused by name rather than read as though it
were the file the linker expected. A name in the symbol table is a place in a section, an undefined
name, an absolute number or a common block, and those are four cases rather than an index with
arithmetic done to it, because an absolute name turned into a section index is a place that does not
exist. A relocation of a type this linker does not apply - anything other than `R_X86_64_64`,
`R_X86_64_PC32` and `R_X86_64_PLT32` - is refused by name at the resolver, since a field left holding
a number the linker never computed is an object that looks linked and is not. A constructor array,
`.init_array` or `.fini_array`, is refused because the startup this linker produces does not call
constructors, so the section would be placed and never called. A common block is refused because its
place is the linker's to choose and this linker chooses nothing it was not told to place, and an
address a section arrives with is refused rather than honoured, because the layout decides where
every section goes and an address that was ignored in silence would leave a reader believing it was
used. The layout cursor only ever moves forward, and every move is checked: a section whose size or
alignment would take it past the last address is refused, because a cursor that wrapped would place
two sections at one address and the linked program would be silently wrong. A name's
place in the map is a section and an offset, or an absolute number with no section, which is what a
relocation against an absolute name adds; every refusal names the file it came from rather than an
index into the linker's argument list. Each refusal has its row in `docs/diagnostics.md` and its case
in `compiler/tests/linker.rs`.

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

Four of the chapter's pieces are implemented, and each one says below what it rests on. The
bootstrap compiler has a native back end (§31.2), the YEV Assembler with YMA (§31.3) and an ELF64
object file, and none of the rest: there is no linker, no ABI document, no debugger and no YDI. The
bootstrap stages above are Phases 11, 12 and 13 in [../ROADMAP.md](../../ROADMAP.md), and the
acceptance criteria in part [27](27-milestones-and-acceptance.md) are the test that says each one is
done.

What exists, and what it is held by:

- **The back end** (phase 11, closed at `9e5bb3c`): instruction selection, legalisation by refusal,
  frame construction, a line table in a debug build, unwind information for every function and every
  runtime routine, and a first-cut register allocator. Its object is produced by the host's `as` and
  `ld`, which are the stopgap §31.3 to §31.6 replace; the record is `docs/reviews/phase-11.md`.
- **The assembler** (phase 12, in progress): the YMA text, its parser, the table of 115 forms over 68
  mnemonics, the length rule measured over the 1,451 distinct instruction lines the back end emits,
  the encoder held to the host's bytes over those same lines, and an ELF64 relocatable object the
  host's `ld` links and whose frames `readelf` decodes. Not yet: the linker, the ABI document, the
  disassembler, and the line table in the object.

The compiler still reaches a program through the host's assembler and linker. Nothing in this
chapter is claimed as finished until its own tests say so, and the two stopgaps are named where they
are used rather than left for a reader to discover.
