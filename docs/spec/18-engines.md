# 18 — The YEV engines

**Status:** normative. **Merged from:** Draft §18 (the engine catalogue and its
priority order); Mobile §5–§9 (the engines the mobile extension document
specifies, and their grades).

An engine is a fundamental component that coordinates a complex service and offers
a stable API. Some engines may start as libraries and become independent subsystems
when they mature.

## 18.1 The engine catalogue

| Engine | Core functions | Priority |
| --- | --- | --- |
| YEV Compiler Engine | Analysis, types, YIR, optimisation, code generation. | P0, essential |
| YEV Runtime Engine | Program execution, resources, exception management. | P0, essential |
| YEV Memory Engine | Ownership, borrowing, allocators, resource tracking. | P0, essential |
| YEV Task Engine | Tasks, scheduling, cancellation, structured concurrency. | P0, essential |
| YEV Package Engine | Dependency resolution, fingerprints, registry, locking. | P0, essential |
| YEV Build Engine | Dependency graph, incremental compilation, caching. | P0, essential |
| YEV Diagnostics Engine | Errors, warnings, source maps, debug information. | P0, essential |
| YEV Native Bridge | JNI, Apple interfaces, the C ABI and platform services. | P1, essential for phones |
| YEV UI Engine | The declarative tree, state management, lifecycle. | P1 |
| YEV Layout Engine | Responsive layout, constraints, measurement, positioning. | P1 |
| YEV Rendering Engine | Two-dimensional drawing, GPU acceleration, layer compositing. | P1 |
| YEV Animation Engine | Motion, transitions, timing. | P1 |
| YEV Navigation Engine | Routes, screens, deep links. | P1 |
| YEV State Engine | Reactive state, computed dependencies, selective updates. | P1 |
| YEV Resource Engine | Images, fonts, audio, multi-resolution resources. | P1 |
| YEV Input Engine | Touch, keyboard, pen, controls. | P1 |
| YEV Accessibility Engine | Screen readers, focus, contrast, interface semantics. | P1 |
| YEV Localization Engine | Languages, translation, pluralisation, formatting, RTL. | P1 |
| YEV Network Engine | HTTP, WebSocket, TLS, connectivity. | P1 |
| YEV Storage Engine | Files, preferences, encrypted storage, databases. | P1 |
| YEV Security Engine | Permissions, secrets, access policies, auditing. | P1 |
| YEV Media Engine | Audio, video, images, encoding, media capture. | P2 |
| YEV Graphics 3D Engine | Scenes, cameras, materials, lighting, meshes. | P2 |
| YEV Device Engine | Camera, location, sensors, haptics, sharing. | P2 |
| YEV Test Engine | Tests, simulation, coverage, randomised testing. | P1 |
| YEV Observability Engine | Logs, metrics, tracing, crash reports. | P1 |
| YEV Plugin Engine | Running isolated plugins under capability policies. | P2 |
| YEV ML Engine | Running machine-learning models through trusted back ends. | P3 |
| YEV Cloud Engine | Distributed builds, corporate stores, CI integration. | P3 |
| YEV Native Backend Engine | Machine instruction generation, register allocation, encoding, architecture-specific optimisations. | P0, becoming P1: essential to independence |
| YEV Assembler Engine | Parsing and assembling YMA, producing object files, verifying instructions. | P1 |
| YEV Linker Engine | Symbol and dependency resolution, relocation, linking, native output. | P1 |
| YEV ABI Engine | Type and call layout, symbols, compatible linking between modules. | P0, essential |
| YEV Debugger Engine | Breakpoints, stepping, task tracing, variables and resources. | P1 |

**YEV-ENG-01.** Adding an engine's name to this specification does not create it.
An engine does not become "YEV's own" until it has a defined API, an execution
owner, tests, documentation and independent maintenance.

## 18.2 The mobile engines

The mobile extension document specifies the engines a mobile application needs and
grades them. Part [32](32-mobile-platform.md) carries their behavioural detail:
the device capability layer, the permission broker, local data, networking,
lifecycle, background work, media and on-device intelligence. The grades are:

| Area | Engines | Grade |
| --- | --- | --- |
| Interface | YEV UI and Layout Engine, State Engine, Navigation Engine | P0 |
| Interface, advanced | Animation and Graphics Engine, Accessibility Engine | P0 for accessibility, P1 for animation |
| Device | Camera, Media and Photo, Audio, Video, Location, Maps, Sensors, Bluetooth and NFC, Biometric authentication, Contacts and Calendar, Files and Share, Haptics | P0 for camera, media picker and files; P1 for the rest |
| Data and network | Local Database, Secure Storage, Network, Offline-first and Sync | P0 |
| Lifecycle | Lifecycle Engine, Background Work Scheduler, Push Notifications and Deep Links | P0 |
| Intelligence and media | On-Device AI, Image and Document Processing, Media Session | P2 for AI, P1 for document processing |
| Security | Mobile Security Engine, Privacy Manifest and Data Inventory, Trust and Package Verification | P0 |
| Tooling | Studio Mobile, Formatter, Linter, Language Server, Debugger, Profiler, Memory Inspector, UI Test Engine, Device Farm, Snapshot Tester, Fuzzer, Crash Diagnostics, Documentation Engine | P0 for the core set, P1 for the advanced set |

**YEV-ENG-02.** Where this specification and the mobile extension document assign
different grades to the same engine, the difference is recorded in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), Q-08, and the higher grade holds until the
author decides.

## 18.3 The implemented subset

None of these engines exists. The bootstrap compiler has one builtin, `print`, and
no engine interface. The engine work begins with Phase 16 in
[../ROADMAP.md](../../ROADMAP.md), after the language, the compiler and the native
toolchain can carry it.
