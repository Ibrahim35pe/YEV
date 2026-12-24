# 16 — The compiler, the intermediate representation and optimisation

**Status:** normative. **Merged from:** Draft §16, §16.1–§16.4.

## 16.1 The compilation pipeline

| Stage | Function | Output |
| --- | --- | --- |
| Lexer | Splits the text into tokens. | Token stream |
| Parser | Builds the syntax tree. | AST |
| Name resolution | Resolves names, modules and scopes. | Bound AST |
| Type checking | Verification, inference and constraints. | Typed AST |
| Ownership and effect analysis | Ownership, lifetimes, effects and concurrency. | Verified HIR |
| YIR generation | Produces the independent YEV intermediate form. | YEV IR |
| Optimisation | Constant, intra-module and cross-module optimisation. | Optimised IR |
| Back end | Generates instructions for the target. | Object or assembly |
| Link and package | Linking, resources and packaging. | Executable or application bundle |

**YEV-CMP-01.** The pipeline stages MUST be separable, and each stage MUST have a
verifiable output. A stage MUST NOT consume the output of a stage that did not run.

## 16.2 The YEV intermediate representation (YIR)

**YEV-CMP-02.** YEV MUST have an intermediate representation that is independent of
any back end, typed and verifiable, with an SSA model at the appropriate stage.
**YEV-CMP-03.** The target decision is to lower YIR directly through the YEV Native
Backend into machine instructions and object files.
**YEV-CMP-04.** LLVM or an external tool MAY be used as a temporary bridge during
the bootstrap stage or for a verification comparison, but that is not a mandatory
part of the language specification, and YEV's semantics and public interfaces MUST
NOT depend on LLVM IR.

Part [31](31-independence-and-native-toolchain.md) fixes the final policy.

## 16.3 Optimisations

- Constant folding and constant propagation.
- Dead code elimination and dead store elimination.
- Inlining and devirtualisation within size limits.
- Escape analysis and stack allocation where safety is proven.
- Loop unrolling and vectorisation where the target suits them.
- Optional link-time optimisation.
- Profile-guided optimisation in a build structure that can be reproduced.
- Optimising the application's size and resources as well as execution speed.

**YEV-CMP-05.** An optimisation MUST NOT change the observable behaviour of a
program, and a mismatch between an optimised and an unoptimised build is a
compiler defect, not a language difference.

## 16.4 Build profiles

| Profile | Purpose |
| --- | --- |
| Debug | Full symbols, extended safety checks, fast builds. |
| Release | Performance and size optimisations, and hiding debug information that is not necessary. |
| Profile | Realistic measurement with symbols that allow performance analysis. |
| Sanitized | Runtime memory and concurrency checks in the supported environments. |
| Reproducible | Locked sources, tools and fingerprints to produce identical outputs where possible. |

## 16.5 The implemented subset

The bootstrap compiler implements the first three stages only: lexer, parser and a
resolver that performs static checks. There is no type checking, no ownership
analysis, no IR and no optimisation, and the program is executed by a tree-walking
interpreter. Its design keeps the stages in separate modules with plain data
between them, so that each can be replaced by a real stage later.

The conformance suite that pins this part down starts in Phase 1, and YIR with the
native back end in Phase 11, in [../ROADMAP.md](../../ROADMAP.md).
