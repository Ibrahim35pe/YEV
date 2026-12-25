# 01 — Vision, scope and what YEV is not

**Status:** normative. **Merged from:** Draft §1 (executive summary, vision,
success, what YEV is not); Mobile §1 (purpose, platforms in scope, in and out of
scope), Mobile Appendix B (what must not be claimed).

## 1.1 What YEV is

YEV is a general-purpose, ahead-of-time compiled, statically typed, multi-paradigm
programming language, designed for building complete software products: mobile
applications, desktop applications, developer tools, back-end services, libraries,
games and graphics, and systems tools. It ships with an integrated ecosystem for
managing projects and packages, building, testing, debugging and publishing.

YEV is a language of its own. Its grammar, compiler, core, type system, standard
library, package manager, developer tools and application engines are designed for
YEV and are not borrowed from another language.

**YEV-SCOPE-01.** A YEV project MUST be written in YEV. The product logic, the
data, the interfaces and the project's own build description are YEV. A developer
MUST NOT be required to write another programming language to build an ordinary
YEV application.

The first compiler is written in an existing language while the project is being
founded, and then a YEV compiler is built with YEV itself. That is a bootstrap, and it
does not mean the language depends on the host language: the host builds the first
compiler, the first compiler builds the second, and the second is written in YEV and
builds YEV. A reader who finds Rust in this repository has found the tool that built
the first compiler, not a language YEV projects are written in.

**YEV-SCOPE-02.** Host-language code MAY exist inside the compiler, the bootstrap
chain, the platform adapters and the runtime. It MUST NOT appear in a user's
project, and it MUST NOT grant YEV programs types, syntax or runtime capabilities
that this specification does not define.

## 1.2 The vision

One language and one set of tools that let a developer write the logic, the data,
the interface and the device integration of a product inside one organised
project, and then build native outputs for every supported platform.

"One language" does not mean the operating systems become identical. Platform
integration surfaces and per-system services remain, and YEV exposes them honestly
rather than pretending they do not exist.

## 1.3 What success means

- A stable, published language specification; unambiguous parsing rules; error
  messages a programmer can understand.
- A compiler that produces native executables for the supported architectures,
  with debug information and analysis tools.
- A memory model that is safe by default, and structured concurrency that
  reduces data races.
- A coherent standard library, a dependable package manager, and a build that can
  be reproduced.
- A UI framework and platform integration that make complete applications
  possible, while respecting the Android and iOS lifecycles and the platforms'
  signing and distribution requirements.
- Performance, safety and compatibility measured by published tests, instead of
  impressions or marketing claims.

## 1.4 What YEV is not

- It is not an operating system that replaces Android or iOS, and it does not
  replace the system kernel or its policies.
- It is not a promise that one piece of code covers every interface or every
  device-specific capability without an integration layer.
- It is not a bundle containing every library in the world; it provides core
  interfaces and allows trusted specialised packages.
- It is not a finished compiler today. The documents this specification merges
  describe the target design.
- It is not a replacement for platform SDKs, signing tools, developer accounts or
  store policies.

## 1.5 Scope of the language specification

**Platforms in scope.** The whole ecosystem targets Android and iOS first, then
Windows, macOS, Linux, the web and server environments. Part
[25](25-platform-targets-and-packaging.md) fixes what each target must produce.

**Platforms in scope for the mobile extensions.** The mobile extension document
limits itself to mobile applications only: Android and iOS, including Android
tablets and iPad as device classes rather than as separate software platforms. It
states explicitly that desktop applications, operating systems, server programs as
standalone products, web or WebAssembly as an application platform, embedded
systems and microcontrollers, standalone game engines, and replacing the Android
or iOS kernel are outside its scope. That is a scope statement about the mobile
document, not a restriction on the rest of the ecosystem, which parts
[17](17-core-and-runtime.md) and [25](25-platform-targets-and-packaging.md)
continue to define.

**What the mobile extensions must cover.** Complete applications with multiple
screens, navigation flows and data state; integration with the camera, the
microphone, images, files, location, sensors and short-range communication; local
storage, databases, networking, synchronisation and notifications; security,
privacy, consent and system permissions; unit, UI, device and emulator testing
and performance analysis; and the production of Android and iOS install and
distribution artefacts with release management.

**A boundary that holds for the mobile extensions.** A mobile application MAY talk
to a server over the network. Building that server is not part of the mobile
extensions' scope.

## 1.6 Scope note

No implementation can be shown to be faster than every other language, or
"better", before it exists and has independent benchmarks. The goal of this
specification is a competitive design that can be verified, not an unproven claim
of superiority. Every performance claim MUST be published with its measurement
environment, as part [23](23-testing-debugging-and-performance.md) requires.

## 1.7 What must not be claimed

These prohibitions are normative for documentation, release notes, store listings
and any other public statement about YEV.

**YEV-CLAIM-01.** It MUST NOT be said that a YEV application runs in the
background continuously; the operating system decides.
**YEV-CLAIM-02.** It MUST NOT be said that every feature is available on every
device; some functions depend on hardware, the system version or a permission.
**YEV-CLAIM-03.** It MUST NOT be said that one source produces one identical
artefact for every platform; one project produces per-platform outputs.
**YEV-CLAIM-04.** It MUST NOT be said that YEV removes the need for official
signing tools, developer accounts or store policies.
**YEV-CLAIM-05.** Security compliance or high performance MUST NOT be claimed
before documented tests on representative devices.
