# 28 — Risks and the decisions still open

**Status:** normative. **Merged from:** Draft §28 (the risk table and §28.1 the
decisions needing final approval); Mobile §18 (the mobile risk table).

## 28.1 The risks

| Risk or question | Effect | Proposed handling |
| --- | --- | --- |
| Scope breadth | Trying to build a language, a compiler, a UI, engines and platforms at once delays the project. | Fix a small MVP, define acceptance milestones, and put the language and the compiler before Studio. |
| Complexity of ownership | A hard learning curve, or rejection by programmers who have valid programs. | Lifetime inference, strong diagnostics, repair tools and developer-experience review. |
| iOS compatibility | The limits of the SDK, Xcode, signing and the build environment. | Treat the Apple toolchain as part of the release requirements, not as a detail to handle later. |
| Quality of multi-platform UI | Different component behaviour and accessibility. | Support native components, a platform bridge, and custom drawing where it is needed. |
| Package security | A malicious package or a compromised dependency. | Signing, a lock file, an SBOM, vulnerability scanning, and plugin permissions. |
| Multiple back ends | Behaviour and performance differences between architectures. | ABI conformance tests, a compatibility matrix, and one reference back end at the start. |
| The name YEV | A name, trademark or repository conflict. | A legal check, namespaces, repositories and trademarks before announcement. |
| Claims of superiority | Faster marketing of a language without measurement. | Publish open benchmarks and fair comparisons across several work classes. |

## 28.2 Mobile risks

| Topic | Risk | The decision needed before implementation |
| --- | --- | --- |
| A fully unified interface | It may produce an unnatural experience or lose platform features. | Decide whether each element is native, custom or hybrid. |
| Dependence on system tools | SDK or store-term changes may affect the build chain. | Define the Android and Apple tool-version support and update policy. |
| Background work | Applications may expect continuous execution that is not allowed. | Define a scheduling model that reflects each system's constraints. |
| Permissions | User refusal or a change in system policy may disable a feature. | Define a degradation policy and alternative paths for each feature. |
| Media and artificial intelligence | High memory, heat and battery consumption. | Define resource limits, quality control and cancellation. |
| Security | External packages widen the attack surface. | Review packages, signing, SBOMs and the vulnerability policy. |
| Compatibility | Variation across Android devices and iOS versions. | A reference device matrix and a declared minimum. |
| The developer's independence from other languages | System integration may need internal adaptation modules. | Guarantee that the developer does not need to write a platform language for ordinary use. |

## 28.3 Decisions that need final approval before release 1.0

The source document lists these as open. Each one is also recorded in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) with the current state of the decision and
what it blocks.

1. Will YEV allow multiple interface inheritance with a default implementation of
   several traits? **Proposed:** yes for interfaces and traits, no for multiple class
   inheritance.
2. Will it adopt exceptions, or `Result` only? **Proposed:** both, with clear
   guidance towards expected errors.
3. Will the language include macros in 1.0? **Proposed:** an annotations system
   first, and macros after the compiler stabilises.
4. Will the interface be native per platform, or one unified rendering engine?
   **Proposed:** a hybrid model with a per-component policy.
5. What is the minimum set of supported architectures in the first release?
   **Proposed:** ARM64 first for phones and x86-64 for development tools, then an
   expanded matrix.
6. Will an optional garbage collector be added? **Proposed:** not in the first core;
   memory regions and limited reference counting are studied.

## 28.4 What the specification itself has not settled

Beyond the six decisions above, merging the two documents exposed questions that
neither document answers. They are listed in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), and each one names what it blocks. The most
important are the Unicode normalization and confusable policy (Q-05), the
relationship between Mobile IR and YIR (Q-07), and the naming collision between the
platform and mobile milestone ladders (Q-09).

Q-01, the meaning of `let` against the bootstrap compiler, is closed: the
specification's reading won, and the compiler enforces it (`YEV3010`, `YEV3011`).
