# Phase 1 evidence: the specification baseline and the conformance harness

This file is the evidence a reviewer checks against the pushed commit. Each row of
the first table is a requirement of Phase 1 in [`ROADMAP.md`](../ROADMAP.md) §Phase 1,
the command that proves it, and what the command shows. Nothing here is a claim
about code the commit does not contain: run the commands on a clean checkout of the
commit and they either pass or they do not.

Everything below was run in this repository before the commit was pushed, with a
stable Rust toolchain (`rust-toolchain.toml`) and no network access.

## The requirements, and the command that proves each

| Requirement | Command | What it shows |
| --- | --- | --- |
| The conformance suite exists and runs under `cargo test`, and every case in it passes. | `cargo test --test conformance` | 2 tests: `the_conformance_suite_passes` runs all 42 programs and compares each with its `<name>.out` or `<name>.err`; a second test fails when a case has no expectation, both expectations, or an expectation has no case. |
| Every rule in part 06 §6.1–§6.3 has at least one positive and one negative case, and a test fails if a rule has none. | `cargo test --test conformance_map` | 3 tests over [`docs/spec/conformance/README.md`](../spec/conformance/README.md): every rule the part states has a row, no row names a rule the part does not state, every case a row names exists with its expectation, and every side is either a case or a `none:` with a reason. |
| The reserved-word list is enforced: a reserved word used as a name is rejected with the documented diagnostic. | `cargo run -- run tests/conformance/cases/reserved_word_as_name.yev` | `error[YEV1010]` at line 2, column 5, naming the word and why it is reserved. The same case is in the suite, so CI enforces it. |
| `yev --version` prints the language version, the compiler version and the edition, and a test asserts the exact output. | `cargo run -- --version` and `cargo test --test cli version_and_help_are_available` | `language 0.1`, `compiler 0.1.0`, `edition 2026`; the test pins the three lines exactly. [`docs/VERSION.md`](../VERSION.md) states what each identity promises. |
| Continuous integration runs the conformance suite as its own step. | `cargo test` in CI; the step is `.github/workflows/ci.yml` line 38, `Run the conformance suite` | A red suite is a red step of its own, not a generic test failure. |
| Diagnostics are data: every diagnostic has a stable code, documented, and the documentation cannot drift. | `cargo test --test diagnostics_doc` | 4 tests: every code the compiler raises is documented, no documented code is stale, no code is used for two conditions, and every code carries its phase's prefix. |
| The lexical surface of part 06 is implemented: comments, keywords, literal forms, text. | `cargo test --test conformance` and `cargo run -- run examples/fib.yev` | The cases `comments`, `doc_comments`, `number_bases`, `float_forms`, `literal_suffixes`, `multiline_text`, `escapes`, `print_text`, `arabic_identifiers` and the six examples run and print their expected output. |
| `let` is immutable and `var` is mutable, with a case proving a `let` reassignment is rejected. | `cargo test --test conformance` | `let_reassignment` must fail with `YEV3010`; `var_reassignment` must print `11`; `parameter_is_bound_once` must fail with `YEV3011`. |
| The decisions that block the lexical freeze are answered and written into part 06. | read part 06 §6.1–§6.3 and [`OPEN-QUESTIONS.md`](../spec/OPEN-QUESTIONS.md) | Q-12 is closed (English keywords, identifiers in any language) and written into §6.2; Q-05 is open, with the conservative reading (no normalization, no confusable error) written into §6.1 and pinned by `arabic_identifiers`. |
| Formatting and linting are clean, so a reviewer is reading the same code CI accepted. | `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` | Both exit zero. |

The whole suite, as CI runs it:

```console
$ cargo test
98 unit tests, 10 CLI tests, 2 conformance tests, 3 map tests, 4 diagnostics-document
tests, 3 example tests and 1 doctest: 121 tests, all passing.
```

## What this phase deliberately does not build

These are gaps, stated so that no reader mistakes the phase for more than it is.
Each is recorded in the specification part that owns it, not only here.

| Not built | Why, and where it is recorded |
| --- | --- |
| Controlled interpolation in text literals (part of YEV-LEX-06) | Not implemented. Part 06 §6.4 records the gap; the phase froze the rest of the text surface so interpolation can be added without changing it. |
| Unicode normalization and the confusable warning (YEV-LEX-03) | Q-05 is the author's decision and is still open. The compiler implements the conservative reading and says so in §6.1 and in the map. |
| A runtime meaning for `#Type` suffixes | The suffix is lexed, its name is checked against part 07 §7.1 and the value is checked against the type's range. Selecting a runtime type is the type system's job, which is Phase 2; §6.4 says so. |
| `const` | Reserved and rejected as a name (`YEV1010`), not implemented. Phase 2 delivers it. |
| A second implementation checked against the suite | The suite is written to be that contract, but no second implementation exists yet. That is Phase 13's self-hosting work, not this phase's. |

## How a reviewer can check this quickly

```bash
git clone https://github.com/Ibrahim35pe/YEV && cd YEV
cargo test                     # 121 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo run -- --version         # three identities
ls tests/conformance/cases | wc -l   # 84 files: 42 programs and 42 expectations
```

The commit to review is the one that adds this file. Its CI run is linked from the
commit's status on GitHub, and the conformance suite is its own step in that run.
