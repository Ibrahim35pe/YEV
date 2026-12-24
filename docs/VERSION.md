# Version policy

`yev --version` reports three separate identities, because they are three separate
things and one may change without the others (part
[26](spec/26-governance-and-versioning.md) YEV-GOV-02):

```console
$ yev --version
language 0.1
compiler 0.1.0
edition 2026
channel nightly
```

| Identity | What it names | What a change promises |
| --- | --- | --- |
| `language` | The language version a program is written against: the meaning of its text. | Semantic versioning (YEV-GOV-01): MAJOR for a breaking change to a valid program, MINOR for a compatible addition, PATCH for a correction that changes no meaning. |
| `compiler` | The version of this compiler binary. | MAJOR, MINOR and PATCH of the implementation: a new compiler version may fix a defect or add a diagnostic, and the language version stays where it was. |
| `edition` | The language edition this compiler implements, a year. | An edition may change defaults and surface syntax while keeping old programs compiling under their own edition. `2026` is the first. |
| `channel` | The release channel this build belongs to (part 26 §26.2). | Stable, Beta, Preview and Nightly promise different levels of stability. This build is `nightly`: it is built from the development branch, it may change between commits, and two builds of it are not promised to behave identically. |

## What the numbers mean today

- The language is at `0.1`: the lexical surface is frozen (part
  [06](spec/06-lexical-structure.md)) and the type system, modules and the rest are
  not implemented. A `0.x` version promises that the meaning of the frozen surface
  will not change silently; it promises nothing about the parts that do not exist.
- The compiler is at `0.1.0`: the bootstrap compiler, a Rust program, described in
  [`SPEC.md`](../SPEC.md).
- The edition is `2026`: the first edition, and the only one the compiler accepts.
- The channel is `nightly`. Part 26 §26.2 lists four channels and what each
  promises; the bootstrap compiler is the nightly one, and the other three arrive
  with release management in Phase 13, which is also when the channels stop being a
  single constant and start being a build decision.

## What is not yet promised

`0.x` is not a compatibility promise in the sense YEV-GOV-01 gives `1.0`. Until the
language reaches `1.0`, a MINOR change may still alter behaviour, and it is recorded
in the changelog when it does. The pre-1.0 rules of the release policy, and the
compatibility matrix between the language, the compiler, the ABI and the standard
library, are part of the release work in Phase 13.

A test pins the exact output of `--version`
(`compiler/tests/cli.rs`, `version_and_help_are_available`), so a change to any of
the three identities is a visible, deliberate change.
