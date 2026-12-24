# The YEV specification

This directory is the normative specification of YEV: the language, its core, its
compiler and toolchain, its libraries, its application engines, its platform
integration and its ecosystem. It is written from two source documents, both of
them the design's author's own work, and both kept in `source/`:

| Source | File | Contents |
| --- | --- | --- |
| Draft 0.2, 24 December 2026, 66 pages | `source/YEV-specification-draft-0.2-ar.txt` | The foundational specification: vision, design decisions, the whole language, the toolchain, the native toolchain and the independence policy. |
| Mobile Extensions 0.1, 24 December 2026, 32 pages | `source/YEV-mobile-extensions-0.1-ar.txt` | The mobile extension document: Android and iOS application development, device capabilities, lifecycle, permissions, offline work, mobile tooling and distribution. |

`source/` holds the complete text of both documents, in Arabic, exactly as written:
page footers removed, spacing normalised, nothing reworded and nothing omitted. The
PDF originals are the visual record and stay with the design's author; the text files
are here so that every requirement is searchable and diffable inside the repository.

The Arabic files are the authority. This directory is their merge: nothing in
either document is dropped, and material that appeared in both appears here once.
Where the two documents, or one document against itself, cannot both be satisfied,
the conflict is written down in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) rather than
silently resolved.

## How to read it

- **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** carry the force
  they carry in the source documents: «يجب» is MUST, «ينبغي» is SHOULD, «يجوز» is
  MAY. Nothing in this directory raises or lowers a requirement's force.
- A name, a function signature or a YEV snippet in this specification is a
  specification proposal. It is **not** evidence that the thing exists. Code
  samples show the intended shape and behaviour; they are not running programs
  unless a test in this repository runs them.
- **Status lines.** Each part carries a status. `normative` means the part binds
  the implementation. `provisional` means the source document itself marks the
  material as a proposal awaiting a decision (see OPEN-QUESTIONS.md). `deferred`
  means the part describes something scheduled for a later milestone and no
  implementation claim is made for it.
- **Source mapping.** Each part opens with the sections of the two source
  documents it merges, so any sentence here can be traced back to the Arabic
  original.

## The parts

| Part | Title | Status | Merged from |
| --- | --- | --- | --- |
| [01](01-vision-and-scope.md) | Vision, scope and what YEV is not | normative | Draft §1; Mobile §1, Appendix B |
| [02](02-prior-art.md) | Prior art: the reference languages and platforms | normative | Draft §2 |
| [03](03-design-principles.md) | Design principles and non-negotiable rules | normative | Draft §3; Mobile §2 |
| [04](04-ecosystem-architecture.md) | The shape of the YEV ecosystem | normative | Draft §4; Mobile §3 |
| [05](05-projects-modules-and-imports.md) | Files, projects, modules and imports | normative | Draft §5 |
| [06](06-lexical-structure.md) | Lexical structure, keywords and literals | normative | Draft §6 |
| [07](07-types-and-values.md) | The type system and values | normative | Draft §7; Mobile §4.1 |
| [08](08-functions-and-expressions.md) | Functions, procedures and expressions | normative | Draft §8 |
| [09](09-object-model.md) | The object model: structs, classes, records, traits, actors | normative | Draft §9 |
| [10](10-control-flow-and-patterns.md) | Control flow, pattern matching and iteration | normative | Draft §10 |
| [11](11-memory-and-ownership.md) | Memory, ownership and safety | normative | Draft §11 |
| [12](12-errors-and-contracts.md) | Errors, results, exceptions and contracts | normative | Draft §12; Mobile §4.4 |
| [13](13-concurrency.md) | Concurrency, tasks and streams | normative | Draft §13 |
| [14](14-metaprogramming-and-reflection.md) | Metaprogramming, macros, reflection and generation | normative | Draft §14; Mobile §4.2, §4.5 |
| [15](15-packages-and-supply-chain.md) | Packages, dependencies and the supply chain | normative | Draft §15; Mobile §12 |
| [16](16-compiler-and-ir.md) | The compiler, the intermediate representation and optimisation | normative | Draft §16 |
| [17](17-core-and-runtime.md) | The core, the runtime and resource management | normative | Draft §17 |
| [18](18-engines.md) | The YEV engines | normative | Draft §18 |
| [19](19-user-interface.md) | Applications and the YEV UI | normative | Draft §19; Mobile §5 |
| [20](20-standard-library.md) | The standard library and its function catalogue | provisional | Draft §20 |
| [21](21-interop-and-platform-boundaries.md) | Interoperability and native boundaries | normative | Draft §21, §31.9 |
| [22](22-tooling.md) | The command line, YEV Studio and the tooling contract | normative | Draft §22; Mobile §11 |
| [23](23-testing-debugging-and-performance.md) | Testing, debugging, analysis and performance | normative | Draft §23; Mobile §11.1, §11.2 |
| [24](24-security-privacy-and-accessibility.md) | Security, privacy and accessibility | normative | Draft §24; Mobile §10 |
| [25](25-platform-targets-and-packaging.md) | Platform targets and final packaging | normative | Draft §25; Mobile §13 |
| [26](26-governance-and-versioning.md) | Governance, releases and compatibility | normative | Draft §26 |
| [27](27-milestones-and-acceptance.md) | Milestones and acceptance criteria | normative | Draft §27, §31.12; Mobile §16, §17 |
| [28](28-risks-and-open-decisions.md) | Risks and the decisions still open | normative | Draft §28; Mobile §18 |
| [29](29-glossary.md) | Glossary | normative | Draft §29; Mobile §19 |
| [30](30-references.md) | Official references | normative | Draft §30, §31 references; Mobile §20 |
| [31](31-independence-and-native-toolchain.md) | Technical independence and the native toolchain | normative | Draft §31 |
| [32](32-mobile-platform.md) | The mobile platform: lifecycle, capabilities, data, release | normative | Mobile §1, §6–§9, §14, §17.1, Appendix A |

The two PDFs are the record of the design as it was handed over. This directory
is the working form of that design: numbered parts, one topic each, in the order
the implementation needs them. Where a part is thinner than its source, the source
sections named at its head carry the detail and the part must be extended rather
than the requirement dropped.

## Relationship to the rest of the repository

- `SPEC.md` states what the bootstrap compiler implements today, and its own
  status. It is not the specification; it is the record of the implementation.
- `docs/grammar.md` is the grammar the current compiler implements. Part
  [06](06-lexical-structure.md) is the grammar the language is defined to have.
  Where the two differ, the difference is a gap in the compiler, listed in
  [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) and closed by a phase in
  [../ROADMAP.md](../../ROADMAP.md).
- `docs/architecture.md` and `docs/bootstrap.md` describe the bootstrap compiler
  and the bootstrap plan; parts [16](16-compiler-and-ir.md) and
  [31](31-independence-and-native-toolchain.md) define what the finished toolchain
  must be.
