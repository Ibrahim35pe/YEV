# Phase 1 evidence: the specification baseline and the conformance harness

This is the second resubmission of Phase 1. The first review
([`phase-1.md`](phase-1.md)) failed commit `02f9515` with ten defects; the second
([`phase-1-round2.md`](phase-1-round2.md)) failed commit `70d879c` with seven more.
Both review files are committed unchanged. Everything below describes the commit that
adds this file, and every command in it was run on that commit before it was pushed.

## The requirements, and the command that proves each

| Requirement | Command | What it shows |
| --- | --- | --- |
| The conformance suite exists, runs under `cargo test`, and every case passes. | `cargo test --test conformance` | 2 tests: one runs all 58 programs and compares each with its `<name>.out` or `<name>.err`, the other fails when an expectation has no case. |
| Every rule in part 06 §6.1–§6.3 has a positive and a negative check, and a test fails if a rule has none. | `cargo test --test conformance_map` | 3 tests over [`docs/spec/conformance/README.md`](../spec/conformance/README.md): every rule has a row and no row names a rule part 06 does not state; every named case exists and sits on the side its own expectation belongs to; every named test exists. No row uses a "none" escape. |
| The reserved-word list is enforced, and it is the specification's list. | `cargo test --test reserved_words` | 2 tests: the compiler's reserved words equal the §6.2 table read from part 06 itself, both directions; every reserved-for-later word is rejected as a name with `YEV1010`. |
| `yev --version` reports the language version, the compiler version, the edition and the channel, and a test pins the exact output. | `cargo test --test cli version_and_help_are_available` | The test compares the whole of stdout with `language 0.1`, `compiler <crate version>`, `edition 2026`, `channel nightly`, character for character. [`docs/VERSION.md`](../VERSION.md) says what each identity and each channel promises. |
| Continuous integration runs the conformance suite as its own step. | `.github/workflows/ci.yml:38`, `Run the conformance suite` | A red suite is a red step, not a generic test failure. |
| Diagnostics are data: every code documented, none stale, one code per condition, and every stated exception listed. | `cargo test --test diagnostics_doc` | 6 tests: every code the compiler raises is documented; no documented code is stale (retired codes are marked as retired); every code keeps its phase's prefix; one code never carries two messages, read occurrence by occurrence; one message never carries two codes unless the pair is in the document's table of pairs; and a test of the detector itself, so the check cannot stop noticing. |
| The lexical surface of part 06 is implemented. | `cargo test --test conformance` | 58 cases cover comments, keywords, every literal form including exponents, multi-line text, the escapes, Unicode names and case sensitivity. |
| `let` immutable, `var` mutable, a parameter bound once, `const` bound to a literal. | `cargo test --test conformance` | `let_reassignment` → `YEV3010`; `var_reassignment` runs; `parameter_is_bound_once` → `YEV3011`; `const_binding` runs; `const_reassignment` → `YEV3012`; `const_not_a_literal` → `YEV3013`. |
| The 64-bit integer range is exact, including its lowest value. | `cargo test --test conformance` | `integer_bounds` prints `9223372036854775807` and `-9223372036854775808`; `int64_minimum` prints the lowest value with a suffix and without one; `integer_too_large` is rejected with `YEV3014`. |
| The decisions that block the lexical freeze are answered and written into part 06. | part 06 §6.1–§6.3, [`OPEN-QUESTIONS.md`](../spec/OPEN-QUESTIONS.md) | Q-12 closed (English keywords, names in any language); Q-05 open, with the conservative reading written into §6.1 and pinned by `arabic_identifiers` and `emoji_is_not_a_letter`. |
| Formatting and linting are clean. | `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` | Both exit zero. |

```console
$ cargo test
100 unit tests, 10 CLI tests, 2 conformance tests, 3 map tests, 2 reserved-word tests,
6 diagnostics-document tests, 3 example tests and 1 doctest: 127 tests, all passing.
```

## The seven defects round two found, and what changed

| # | Defect | Fix |
| --- | --- | --- |
| 1 | Part 06 §6.1 used `0b1010#Byte` as an example two sentences before forbidding it. | The example is `0b1010#UInt8`. A case, `byte_is_not_numeric`, pins that `1#Byte` is `YEV1016`. |
| 2 | The spec, the evidence and the commit message claimed `1e39#Float32` was rejected, but YEV had no exponent form. | The exponent form is implemented, not dropped: `1e3`, `1E3`, `1.5e2`, `2e-2`, with `YEV1023` for an exponent with no digits, and the exponent makes the literal a float so an integer suffix is `YEV1022`. Part 06 §6.1 and `docs/grammar.md` state the form. Cases: `exponent_forms`, `exponent_does_not_fit` (`1e39#Float16` → `YEV1015`), `exponent_too_large` (`1e400` → `YEV1003`), `bad_exponent`. |
| 3 | `-9223372036854775808#Int64` was rejected, so the lowest 64-bit value was unwritable. | Integer literals are held in 128 bits, so the literal `9223372036854775808` exists and the minus applies to it; the checker refuses a literal above 9223372036854775807 that no minus sign precedes (`YEV3014`), and the interpreter folds a negated literal before narrowing. `integer_bounds` now writes both bounds directly instead of `-…807 - 1`, and `int64_minimum` proves it with and without a suffix. |
| 4 | The range message printed a base-prefixed literal's raw digits. | The message prints the literal as written: `0x100#UInt8` reports "the value `0x100` does not fit in `UInt8`…". Case: `based_literal_suffix_does_not_fit`. |
| 5 | Part 06 §6.4's keyword row omitted `const`. | The row lists `let`, `var`, `const`, `fn`, `return`, `if`, `else`, `while`, `true`, `false`. |
| 6 | The CLI test never asserted a version value, though three documents said it pinned the exact output. | The test now compares the whole of stdout with the four exact lines, including the crate version. A change to any identity fails it. |
| 7 | `docs/diagnostics.md` rule 3 was contradicted by three code pairs the test could not see. | Rule 3 is restated as "one condition, one code, with these pairs as the stated exceptions", and the document now has a table of the four pairs (`YEV3005`/`YEV4006`, `YEV3003`/`YEV4007`, `YEV4002`/`YEV4003`, `YEV3006`/`YEV3007`, `YEV2005`/`YEV2006`, `YEV3009`/`YEV4004`) with why each exists. A new test reads that table and fails if two codes report one message without being listed. Writing it found two pairs the review had not named, and both are now listed. |

The earlier ten defects stay fixed; this commit does not reopen any of them. Two codes
were retired in the process: `YEV1004` (the 64-bit literal limit, now `YEV3014` where
the sign is known) and `YEV1020` (a value that fits its type but not the compiler,
which is the same condition as `YEV3014`). Both are marked retired in the document,
and the document test refuses a retired code that is not marked.

## What this phase deliberately does not build

| Not built | Why, and where it is recorded |
| --- | --- |
| Controlled interpolation in text literals | Not implemented. Part 06 §6.4 records the gap. |
| Unicode normalization and the confusable warning (YEV-LEX-03) | Q-05 is the author's decision and is still open. The compiler normalizes nothing and reports nothing, and §6.1 says so. |
| A `const` whose value is computed | A `const` must be initialized with a literal (`YEV3013`); the constant-expression evaluator arrives with the type system. |
| A runtime meaning for `#Type` suffixes | The suffix is lexed, its name checked, and the value checked against the type's range. Selecting a run-time type is Phase 2. |
| Integer values wider than 64 bits | A literal may hold 128 bits, but a value a program can compute with is 64 bits: a literal above the 64-bit range without a minus sign is `YEV3014`, and beyond 128 bits is `YEV1021`. 128-bit types are Phase 2. |
| The Stable, Beta and Preview channels as a release process | The compiler declares itself `nightly` (part 26 §26.2). Running four channels is release management, Phase 13. |
| A second implementation checked against the suite | The suite is written to be that contract; no second implementation exists yet. |

## How a reviewer can check this quickly

```bash
git clone https://github.com/Ibrahim35pe/YEV && cd YEV
cargo test                       # 127 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo run -- --version           # four identities
ls tests/conformance/cases | wc -l   # 116 files: 58 programs and 58 expectations
bash tools/run-examples.sh       # 6 examples
```

Three checks are worth trying to break, because they are the ones the reviews found
broken: put a passing case on a negative side in
`docs/spec/conformance/README.md` (`cargo test --test conformance_map` must fail); give
one code two messages in `compiler/src/lexer.rs`, or one message two codes
(`cargo test --test diagnostics_doc` must fail); and change a version line in
`compiler/src/lib.rs` (`cargo test --test cli` must fail).
