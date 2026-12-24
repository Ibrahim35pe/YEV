# 27 — Milestones and acceptance criteria

**Status:** normative. **Merged from:** Draft §27 (the milestone table and the
measurable quality criteria), §31.12 (the roadmap amendment), §31.11 (the
independence acceptance criteria); Mobile §16 (the mobile implementation stages),
§17 and §17.1 (mobile acceptance and the reference application).

The source documents contain three milestone ladders: the platform milestones in
Draft §27, the amended platform milestones in Draft §31.12, and the mobile
milestones in Mobile §16. Draft §31.13 states that chapter 31's policy takes
precedence over any earlier wording, so §31.12 governs the platform ladder. The
mobile ladder is a separate track. The three-way naming collision is recorded in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), Q-09.

## 27.1 The platform milestones (as amended by §31.12)

| Milestone | Outputs | The condition for moving on |
| --- | --- | --- |
| M0 — Specification | Freeze YIR, ABI, object model, YDI, the YMA specification and the back-end interfaces. | RFCs adopted, conformance tests, and binary boundaries fixed. |
| M1 — Language core | An independent front end, the type analyser, and ownership and effect analysis. | The language test suite and the diagnostics suite pass. |
| M2 — First compiler | A transitional back end permitted for the bootstrap stage only, behind an independent back-end interface. | A CLI build, golden tests, and a result comparison. |
| M3 — Native back end | A native back end for AArch64 or x86-64 with a basic assembler and linker. | Native files produced and run without a mandatory external back end. |
| M4 — ABI and debugger | The first target's ABI fixed, plus YDI and the YEV Debugger. | Binary-compatibility tests and real debugging. |
| M5 — Self-hosting | The compiler translated into YEV source and a new compiler rebuilt from it. | Stage 2 and Stage 3 pass. |
| M6 — Phone | Android first, then iOS through the platform tools. | Real applications on devices and simulators, with signing and tests. |

The earlier ladder in Draft §27 defined M0 through M9 (specification, language core,
first compiler, core and runtime, packages and build, developer tools, Android, iOS,
advanced engines, Studio and ecosystem). Every one of those outcomes survives in the
amended ladder or in the phase plan; none is dropped. The difference is the order
and the addition of the native toolchain as an early milestone.

## 27.2 The mobile extension milestones

| Milestone | Priority | Extensions | The condition for moving on |
| --- | --- | --- | --- |
| MOB-0 — The base of the mobile application | P0 | App model, mobile IR, UI, state, navigation, lifecycle, platform adapter, permissions. | A multi-screen demonstration application runs on Android and iOS. |
| MOB-1 — Device capabilities and data | P0 | Network, local database, secure storage, camera, media picker, notifications, files and share. | Real integration scenarios and permission tests. |
| MOB-2 — Quality and security | P0 | Debugger, test engine, basic profiler, static analyser, package verification, privacy inventory. | The basic test matrix passes and a security report exists. |
| MOB-3 — Media and advanced services | P1 | Audio and video, location and maps, sensors, Bluetooth and NFC, haptics, offline sync. | Multi-device tests and documented platform differences. |
| MOB-4 — Intelligent capabilities | P1 and P2 | On-device AI, document processing, advanced animation, meta programming, contracts. | Energy, memory and accuracy measurements and privacy tests. |
| MOB-5 — Distribution completeness | P0 | Release manager, signing workflow, store readiness, migration, reproducible builds. | Signed packages that can be delivered under both platforms' procedures. |

## 27.3 Measurable quality criteria

**YEV-ACC-01.** Every language feature MUST have positive and negative acceptance
tests and diagnostic examples.
**YEV-ACC-02.** The compiler MUST NOT crash on an incorrect program. It produces a
diagnostic that a programmer can understand.
**YEV-ACC-03.** Every public API MUST be documented with its input and output types,
its errors, its effect and its permissions.
**YEV-ACC-04.** Every stable release MUST pass the tests of the platforms and devices
it supports.
**YEV-ACC-05.** Distributed package files MUST be signed, and their source and
fingerprint MUST be verifiable.
**YEV-ACC-06.** Performance reports MUST be reproducible as far as possible and MUST
include the measurement environment.
**YEV-ACC-07.** A complex feature MUST NOT enter stable before its compatibility
tests, documentation and migration tools exist.

## 27.4 The independence acceptance criteria

**YEV-ACC-08.** Declaring the language independent requires all of the following:

- An independent language specification and a reference test suite covering syntax,
  semantics, types, errors, memory and concurrency.
- A documented, independent YIR with a validator that prevents an invalid
  representation reaching the back end.
- At least one native back end that produces instructions and object files without a
  mandatory dependency on LLVM or on another language's compiler.
- A YEV Linker and a YEV Assembler working on at least one stable target, with
  relocation, symbol and ABI tests.
- A documented YEV ABI with versions and binary-compatibility tests, and declared C
  and platform interfaces.
- A YEV Debugger able to debug YEV applications through YDI or a documented
  converter.
- A compiler able to build itself from YEV source inside a published, reproducible
  bootstrap process.
- A complete application built in YEV without writing the application logic in
  another programming language, with documented integration with the SDK and the
  platform's official signing.
- The description "fully independent" MUST NOT be used for marketing before these
  criteria are verified and tests and outputs that others can reproduce are
  published. Even then, "independent" refers to the language and its tools, not to
  doing without operating systems, SDKs or processor specifications.

## 27.5 The mobile acceptance criteria

**YEV-ACC-09.** An extension MUST NOT be considered complete merely because its name
appears in Studio or in an API library. It needs a behavioural description, tests,
documented constraints, platform adapters and compatibility reports.
**YEV-ACC-10.** For every API that touches the device there MUST be documented
success, failure, cancellation and unavailability states.
**YEV-ACC-11.** There MUST be a test on Android and on iOS wherever both are declared
as supported.
**YEV-ACC-12.** The differences between the two platforms MUST be shown to the
developer instead of hidden or ignored.
**YEV-ACC-13.** It MUST be possible to test the interface and its behaviour without
relying on colours or pixels alone.
**YEV-ACC-14.** No unnecessary permissions MUST be requested, and refusal and
revocation after grant MUST be tested.
**YEV-ACC-15.** The necessary state MUST be saved, and process termination and
restart MUST be handled.
**YEV-ACC-16.** A privacy report, a component list and a dependency list MUST be
generated for every production build.
**YEV-ACC-17.** Build outputs MUST be signed through the platform's approved tools.
**YEV-ACC-18.** The minimum limits of supported system versions and devices MUST be
documented.
**YEV-ACC-19.** Performance and energy-consumption tests on reference devices MUST
exist.

## 27.6 The reference application

**YEV-ACC-20.** There MUST be at least one reference application that combines sign-in,
navigation, a data model, a local database, a network connection, image or camera
use, a notification, secure storage, synchronisation and accessibility support, with
coverage of permission refusal, loss of connection and application restart. It is
built from the same YEV source for both platforms, and then its declared behaviour is
compared across them.

The phase plan in [../ROADMAP.md](../../ROADMAP.md) maps these milestones onto the order
the implementation can actually achieve them, and states which phase is next.
