# 03 — Design principles and non-negotiable rules

**Status:** normative. **Merged from:** Draft §3, §3.1; Mobile §2 (design
principles and success criteria), §2.1 (availability grades).

## 3.1 The architectural decisions

| Area | The base decision | The reason and the limit |
| --- | --- | --- |
| Paradigm | Multi-paradigm: procedural, object-oriented, functional and declarative. | Allows applications, systems and libraries to be built without trapping the developer in one style. |
| Types | Statically typed with automatic inference. | Early checking while reducing repetition in the code. |
| Compilation | AOT by default; JIT optional for development tools or server environments in the future. | Serves mobile applications and native distribution, and does not impose a JIT on iOS. |
| Memory | Safe ownership and borrowing by default, with deterministic resource management. | Lifetime and resource control without a mandatory garbage collector on the main path. |
| Errors | `Result`/`Option` for errors and absent values, with thrown errors whose effect is declared. | A clear error path, and no surprise exceptions in public interfaces. |
| Concurrency | `async`/`await`, actors, structured tasks, channels, and checking of data sharing. | Less leakage, fewer races, and controlled cancellation. |
| Interfaces | A native declarative framework bound to the platform engines. | Separating the description of the interface from the drawing mechanism and the platform. |
| Tools | One integrated compiler, package manager, build system, test runner, debugger and profiler. | An integrated, automatable development experience. |

## 3.2 Rules that are not negotiable

**YEV-PRIN-01.** There MUST be no implicit conversion from text to a number, and no
implicit conversion from an optional type to a non-optional type.
**YEV-PRIN-02.** There MUST be no implicit import-everything; explicit imports are
the default.
**YEV-PRIN-03.** There MUST be no access to raw memory or to dangerous system
interfaces without an explicit declaration.
**YEV-PRIN-04.** Standard library interfaces MUST NOT depend on unspecified
behaviour or on an undocumented random order.
**YEV-PRIN-05.** Every asynchronous operation MUST belong to a known task scope
that can be cancelled or awaited.
**YEV-PRIN-06.** Every external package MUST have its version locked and its
content integrity computed, under a trusted-source policy.

## 3.3 The mobile design principles

These principles come from the mobile extension document. They bind every mobile
feature; the verification column is the way each one is proven, and part
[27](27-milestones-and-acceptance.md) makes the proof a condition of a milestone.

| Principle | Design requirement | How it is verified |
| --- | --- | --- |
| One source for the application | One YEV project defines the application logic and its interfaces, with per-platform configuration files where they are needed. | The same functional unit is built for Android and iOS. |
| Native integration | System services are called through documented platform adapters, keeping the platform's own behaviour where it is required. | Integration tests on real devices. |
| Transparency about differences | A feature that is unavailable or restricted on a platform is shown as such instead of being simulated incorrectly. | Platform compatibility reports. |
| Secure by default | Least privilege, explicit consent, secure storage, and no hard-coded secrets in the application. | Assessment against OWASP MASVS. |
| Responsiveness | No heavy work on the interface thread; cancellation and timeouts are supported. | Frame-time and stall measurements. |
| Testability | Every engine offers an interface that can be replaced by a test double. | Unit, integration and UI tests. |
| Privacy | Collect the least data, and document why each piece of data and each permission is used. | Review of the application's data and its SDKs. |

**YEV-PRIN-07.** Every mobile engine MUST provide an interface that can be replaced
by a test double. This is what makes the mobile test matrix in part
[23](23-testing-debugging-and-performance.md) possible.

## 3.4 Availability grades

Every extension carries an explicit availability grade:

- **P0 — essential:** required in the first practical release.
- **P1 — advanced:** added once the base is stable.
- **P2 — optional:** added when a specific mobile use case requires it.

Each feature also states its platform support: Android, iOS, both, or conditional
on the device, the system version or the user's consent. The grade of a feature is
recorded in the engine catalogue in part [18](18-engines.md) and in the mobile
appendices in part [32](32-mobile-platform.md).

## 3.5 Where YEV answers for itself

The source documents are the authority for what YEV is. They are not complete, and
where they are silent the answer must still be YEV's own: a rule taken from another
language by habit is a rule nobody chose, and it will not survive the first
argument about why it is there.

**YEV-PRIN-08.** Where the documents decide a question, the implementation follows
them exactly. Where they are silent, the answer is designed for YEV, written into
the part that owns the question, and stated with its reasoning. A comparison with
another language may appear as evidence of a trade-off; it is never the reason.

This applies to syntax and to meaning. It is not a rule against borrowing ideas;
it is a rule against inheriting a default without deciding it. The author's own
words, recorded on 24 December 2026: «القيمة والدوال وغيرها جديد للغة وليس متكرر
الغة اخر» — values, functions and the rest are new for the language, not a repeat
of another language.

Two answers YEV gave itself in Phase 1, both pinned by conformance cases:

- **Multi-line text** opens and closes with `"""`, keeps every character between
  them including line breaks, and strips no indentation. A language that silently
  removes leading spaces makes a value depend on how the source is formatted.
- **A literal fixes its type with `#` and the type's name** — `255#UInt8`,
  `1.5#Float32` — because the type belongs to the value, not to the name it is
  bound to, and `#` cannot be confused with an annotation or a map key.

The same rule exposed three places where the merge had reached for a foreign
default instead of deciding. They are recorded rather than quietly kept:

| Place | What was imported | State |
| --- | --- | --- |
| Part [07](07-types-and-values.md) §7.1 | `Decimal` described as an IEEE decimal128, which is one implementation of exact decimal arithmetic rather than a decision about YEV's | Open as Q-14 in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md). YEV needs a decimal type that is exact and is not a synonym for a binary float; which representation delivers that is not yet decided. |
| Part [19](19-user-interface.md) | The component catalogue reads as the union of what existing frameworks offer, with no rule saying which parts are native to YEV and which are left to the platform | Open: the part needs YEV's own criterion for what belongs in the catalogue, before Phase 16 builds against it. |
| Part [06](06-lexical-structure.md) YEV-LEX-03 | Unicode normalization and confusables were left as "a policy", which in practice means whatever the nearest language does | Open as Q-05. The compiler implements the conservative reading (normalize nothing, report nothing) and says so, rather than adopting another language's tables silently. |

An imported default that is left in place is a decision, and it has to be a
decision the author made. Until he makes it, the entry above stays open.
