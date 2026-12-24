# 26 — Governance, releases and compatibility

**Status:** normative. **Merged from:** Draft §26, §26.1–§26.4.

## 26.1 The release policy

**YEV-GOV-01.** YEV MUST use semantic versioning: MAJOR for breaking changes, MINOR
for compatible features, PATCH for fixes.
**YEV-GOV-02.** The language's version MUST be separated from the compiler's, the
SDK's, the ABI's and the standard library packages' versions. One may change without
the others within a declared compatibility matrix.

## 26.2 Stability and experimentation

| Channel | Use | Stability |
| --- | --- | --- |
| Stable | Production projects. | Documented API compatibility and security support. |
| Beta | Testing nearly complete features. | May change, with clear notice. |
| Preview | Platform and new engine experiments. | Not suitable for production. |
| Nightly | Daily compiler and language development. | May be unstable and not reproducible between days. |

## 26.3 The deprecation policy

**YEV-GOV-03.** A stable feature MUST NOT be removed without a deprecation period, a
replacement release and a migration tool where one is possible.
**YEV-GOV-04.** The compiler MUST emit deprecation warnings with the version of the
planned removal and a reference to the change.

## 26.4 Licence and governance

**YEV-GOV-05.** The licence of the language, the compiler, the tools, the standard
library and the official packages MUST be stated separately where they differ.
**YEV-GOV-06.** There MUST be a published contribution policy, a security review
process, release management, a change board for the specification, and an RFC
mechanism for approving features.
**YEV-GOV-07.** The name YEV needs a legal and trademark check before public
announcement. No legal verification has been carried out here, and no document may
claim otherwise.

## 26.5 The language version this repository builds

The bootstrap compiler reports one version string and its command line answers
`--version` with it. The specification requires three separate identities to be
reported: the language version, the compiler version and the language edition the
compiler implements.

Closing that gap is part of Phase 1 in [../ROADMAP.md](../../ROADMAP.md): the version
policy becomes concrete, the command line reports the three identities separately,
and a test pins the output.
