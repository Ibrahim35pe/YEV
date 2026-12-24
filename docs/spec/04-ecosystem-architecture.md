# 04 — The shape of the YEV ecosystem

**Status:** normative. **Merged from:** Draft §4; Mobile §3 (the proposed
architecture of a mobile application), §3.1 (the rule against requiring a second
source language), §3.2 (the interface model).

## 4.1 The layers

The ecosystem is made of independent layers with published interfaces. A back end
or a rendering engine can be replaced without changing the language's rules, and
libraries can be developed without modifying the core except when a new
fundamental capability is needed.

| Layer | Component | Responsibility |
| --- | --- | --- |
| Source language | YEV Language | The rules, types, modules, expressions, declarations and programming concepts. |
| Front end | YEV Frontend | Lexing, parsing and semantic analysis, name resolution, type inference. |
| Intermediate representation | YEV IR / YIR | A platform-independent representation of control flow, data, types and ownership. |
| Compiler | YEV Compiler | Verification, IR generation, optimisation, and the production of object files and symbols. |
| Back ends | YEV Native Backends | ARM64 and x86-64 generation, and other targets through LLVM initially. |
| Core | YEV Core | Fundamental types, resource policies, the ABI, and runtime execution. |
| Engines | YEV Engines | Interfaces, drawing, networking, media, storage, concurrency and the rest. |
| Libraries | YEV Standard Library | Public standard interfaces covering common needs. |
| Ecosystem | YEV Packages & Registry | Dependencies, signing, versions and component metadata. |
| Developer tools | YEV CLI / Studio | Project creation, building, testing, debugging, analysis and publishing. |
| Machine-code generation | YEV Native Backend | Instruction selection, register allocation, scheduling, encoding, and the production of code and native object files. |
| Low-level assembly | YEV Assembler | Assembling YEV Machine Assembly into object files, with architecture and instruction verification. |
| Linking | YEV Linker | Symbol resolution, relocation, static and dynamic linking, and the production of executables or frameworks. |
| Binary interface | YEV ABI | Calling rules, type representation, memory layout, symbols and binary compatibility. |
| Debugging | YEV Debugger | Breakpoints, execution tracing, tasks, memory, symbols and crash files. |

**YEV-ARCH-01.** The layers MUST remain separable at their published interfaces.
Replacing a back end or a rendering engine MUST NOT require a change to the
language's rules.

Part [31](31-independence-and-native-toolchain.md) fixes the position of the native
back end, the assembler, the linker, the ABI and the debugger: they are the
targeted, official components of the ecosystem, and LLVM is at most an optional
transitional tool.

## 4.2 The mobile application pipeline

A mobile application is built from one shared YEV application model, then produces
different outputs and integration layers for each platform. The unified interface
MUST NOT hide real differences in permissions, background execution or device
services.

| Layer | Responsibility | Output and contract |
| --- | --- | --- |
| YEV App Model | Defines the application, its screens, state, navigation and resources. | A system-independent application model. |
| YEV Frontend | Semantic analysis, type checking and imports. | An abstract syntax tree and diagnostics. |
| YEV Mobile IR | An intermediate representation of interfaces, state, tasks and device calls. | A stable, analysable and optimisable intermediate form. |
| YEV Optimizer | Safe optimisations, removal of unused code, platform specialisation. | Optimised units that preserve behaviour. |
| Native Target Backend | Produces native output for the target processors and platforms. | ARM64 output as the base, with simulators as needed. |
| YEV Platform Adapter | Binds YEV interfaces to the Android and iOS interfaces. | A system layer with explicit, named capabilities. |
| YEV Mobile Runtime | Runtime services such as tasks, signals and resource management. | Light runtime components that do not impose a full virtual machine on every application. |
| Packaging & Signing | Resources, metadata, signing and distribution bundles. | A valid Android or iOS package for testing or distribution. |

**YEV-ARCH-02.** The toolchain MAY contain internal binding modules or
platform-specific adaptation code. It MUST NOT make writing Kotlin, Java, Swift or
Objective-C a condition of building an ordinary application. The platform's
official interfaces, signing tools and packaging requirements remain operational
requirements of the build chain, not languages required of the YEV developer.

**YEV-ARCH-03.** The relationship between YEV Mobile IR and YIR MUST be defined
before the mobile pipeline is implemented: whether Mobile IR is a specialised
dialect of YIR, a lower layer above it, or a separate representation. Until that
decision is recorded, no component may depend on one reading of it. See
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), Q-07.

## 4.3 The interface model

**YEV-ARCH-04.** YEV MUST offer a high-level interface with layouts, interactive
components and reactive state, together with a rendering engine that chooses
between native elements and custom drawing according to the element type, the
accessibility requirements and performance.

**YEV-ARCH-05.** The system MUST support mixed presentation modes without
confusing a drawn element with a system element that has its own accessibility
semantics or special behaviour.
