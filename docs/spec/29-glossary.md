# 29 — Glossary

**Status:** normative. **Merged from:** Draft §29; Mobile §19.

| Term | Short definition |
| --- | --- |
| AOT | Ahead-of-time compilation to native code before execution. |
| ABI | A binary agreement that fixes the representation of types, the calling of functions and the symbols. |
| AST | An abstract tree representing the syntactic structure. |
| Backend | A component that turns the intermediate representation into a specific executable target. |
| Borrowing | Using a value without owning it, under lifetime and read and modify rules. |
| Capability | An explicit permission to reach a resource. |
| FFI | An interface for dealing with functions and libraries written in other languages. |
| HIR and MIR | Higher- and lower-level intermediate representations above and below the source level. |
| IR and YIR | An intermediate representation for analysis, optimisation and code generation. |
| RAII | Tying a resource's lifetime to a clear ownership scope. |
| SSA | An intermediate representation in which each value has a single assignment. |
| Structured concurrency | A model that places subtasks inside a known parent lifetime and scope. |
| AOT and JIT | Ahead-of-time compilation against compilation during execution. |
| SBOM | A list of the software components and dependencies in use. |
| Sendable | A type permitted to cross a concurrency boundary under its safety rules. |
| YEV Native Backend | YEV's own machine-code generator, which turns YIR into instructions and object files for a target. |
| YEV Assembler and YMA | An assembler and a low-level instruction syntax called YEV Machine Assembly. |
| YEV Linker | A linking tool that resolves symbols and references, relocates, and produces the final file. |
| YEV ABI | The binary standard that fixes calling, type layout, symbols and linking between modules. |
| YDI | YEV's debug information format, which links the source to instructions, symbols and tasks. |
| Bootstrap | Building the first version of a tool with a preliminary host tool or environment. |
| Self-hosting | The compiler's ability to translate and build a version of itself using the language it translates. |
| Relocation | Adjusting address and symbol references when linking or loading object files. |
| Object file | A file containing instructions, data, symbols and relocation information before final linking. |
| Platform Adapter | The binding layer between YEV and the Android or iOS system interfaces. |
| Capability, mobile | A device capability or a service available under conditions. |
| Permission Broker | The component that manages permission requests and their results. |
| Mobile IR | An intermediate representation specific to the mobile application before platform output is generated. |
| Lifecycle | The application states and transitions as the system defines them. |
| Background Work | Limited or scheduled work while the application is not visible. |
| Offline-First | A design that lets the possible functions continue locally without a connection. |
| Privacy Manifest | A declaration describing privacy practices and the use of certain system interfaces, as the platform requires. |
| Native AOT | Generating native execution code before the application runs. |
| Device Farm | A set of devices or emulators used to run tests automatically. |
