# Phase 1 evidence: the specification baseline and the conformance harness

This file answers [`phase-1-round8.md`](phase-1-round8.md), the review of commit
`264697f`. Earlier reviews are in this directory: `phase-1.md`, `phase-1-round2.md`,
`phase-1-round3.md`, `phase-1-round4.md`, `phase-1-round5.md`, `phase-1-round6.md`
and `phase-1-round7.md`. The reviewer wrote them; this file describes the commit that
adds it, and each command below was run on that commit before it was pushed.

## What the phase delivers, and how to see it

Each row names the command to run and the case or test that shows the behaviour. The
rows are what the tests check; where something is not covered, the last table says so.

| Delivered | Command | Where it is visible |
| --- | --- | --- |
| A conformance suite: a `.yev` program per checked rule, with either `<name>.out` (exact output) or `<name>.err` (code, line, column, message). | `cargo test --test conformance` | 77 programs in `tests/conformance/cases/`; `the_conformance_suite_passes` runs them and `every_expectation_belongs_to_a_case` fails on a stray expectation. |
| The map from part 06 §6.1–§6.3 to the cases, checked by a test. | `cargo test --test conformance_map` | `docs/spec/conformance/README.md`; the test fails on a rule with no row, a row naming a rule part 06 does not state, a case that does not exist, or a case on the side its own expectation contradicts. |
| The reserved words of part 06 §6.2, held against the specification. | `cargo test --test reserved_words` | `the_reserved_list_matches_part_06_section_6_2` compares the compiler's list with the table read from part 06; `a_reserved_word_cannot_be_a_name` rejects each reserved-for-later word with `YEV1010`. |
| Four version identities and the policy behind them. | `cargo test --test cli version_and_help_are_available`, `cargo run -- --version` | The test compares the whole of stdout with `language 0.1`, `compiler <crate version>`, `edition 2026`, `channel nightly`; `docs/VERSION.md` says what each identity and each channel promises. |
| The conformance suite as its own CI step. | `.github/workflows/ci.yml:38` | `Run the conformance suite`. |
| Stable diagnostic codes, documented, with the document checked against the compiler. | `cargo test --test diagnostics_doc` | Six tests over `docs/diagnostics.md`: codes documented, retired codes marked, phase prefixes, one message per code, one set of codes per message unless the pair is in the document's table, and a test of that detector. |
| The lexical surface of part 06: comments (including `///` and `/** */`), keywords, decimal/binary/octal/hexadecimal literals, digit separators, exponents, `#Type` suffixes, multi-line text, the escapes, Unicode names, case sensitivity. | `cargo test --test conformance` | 77 cases; `number_bases`, `float_forms`, `literal_suffixes`, `exponent_forms`, `multiline_text`, `escapes`, `comments`, `doc_comments`, `arabic_identifiers` and `case_sensitive` are the positive ones for these forms. |
| `let` bound once, `var` assignable, a parameter bound once, `const` bound to a literal. | `cargo test --test conformance` | `let_reassignment` → `YEV3010`; `var_reassignment` runs; `parameter_is_bound_once` → `YEV3011`; `const_binding` runs; `const_reassignment` → `YEV3012`; `const_not_a_literal` → `YEV3013`. |
| A literal's suffix type checked against the type's range, at both ends, with the sign in view. | `cargo test --test conformance` | `YEV3015`. Refused: `int8_upper_bound`, `int8_lower_bound`, `int16_upper_bound`, `int16_lower_bound`, `int32_upper_bound`, `int32_lower_bound`, `uint8_upper_bound`, `uint16_upper_bound`, `uint32_upper_bound`, `float16_upper_bound`, `float16_negative_upper_bound`, `float32_upper_bound`, `float32_negative_upper_bound`, `suffix_does_not_fit`, `float_suffix_does_not_fit`, `exponent_does_not_fit`, `based_literal_suffix_does_not_fit`. Accepted: `literal_suffixes`, `negative_bounds`. |
| The 64-bit range of a literal value, and the wider bounds it excludes. | `cargo test --test conformance` | `YEV3014` and `YEV1021`. `integer_bounds` and `int64_minimum` print the 64-bit bounds; `integer_too_large`, `int128_below_int64`, `int128_maximum`, `uint128_above_int64` are refused with `YEV3014`; `int128_minimum` and `uint128_maximum` with `YEV1021`. Part 06 §6.1 lists those four bounds with the case for each. |
| The decisions that block the lexical freeze, written into part 06. | part 06 §6.1–§6.3, [`OPEN-QUESTIONS.md`](../spec/OPEN-QUESTIONS.md) | Q-12 closed (English keywords, names in any language), pinned by `case_sensitive` and `arabic_identifiers`; Q-05 open, with the conservative reading in §6.1, pinned by `arabic_identifiers` and `emoji_is_not_a_letter`. |
| Formatting and linting. | `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` | Both exit zero. |

```console
$ cargo test
100 unit tests, 10 CLI tests, 2 conformance tests, 3 map tests, 2 reserved-word tests,
6 diagnostics-document tests, 3 example tests and 1 doctest: 127 tests, all passing.
```

## What this commit changed in answer to the review

| Defect | Change |
| --- | --- |
| `magnitude` on `NumericKind::Integer` had no reader and gave `Int128` and `UInt128` a wrong value. | Removed. `Integer` now holds `min` and `max` only, and both are read by the checker; the float entry holds `max` only, from which the message builds its range. |
| A negated float literal printed its magnitude in the message, and no case had a negative float literal. | The checker handles `Neg` with a typed float literal and keeps the sign, so `-65505.0#Float16` reports `-65505`. Cases added: `float16_negative_upper_bound`, `float32_negative_upper_bound` (refused) and `negative_bounds` (accepted). |
| This file's opening paragraph was a review behind and counted verdict files. | It now names the review it answers and lists the files; it keeps no count of its own. |
| Part 06 §6.1 said `Float32`'s bound is ±3.4e38, which the compiler does not enforce. | It states 3.4028234663852886e38, which is the bound the checker uses and the message prints. |
| The `YEV3014` message was written out twice in `resolver.rs`. | One function, `outside_the_64_bit_range`, and both call sites use it. |

## What this phase does not build

| Not built | Where it is recorded |
| --- | --- |
| Controlled interpolation in text literals. | Part 06 §6.4. |
| Unicode normalization and the confusable warning (YEV-LEX-03). | Q-05 in `OPEN-QUESTIONS.md`; part 06 §6.1 records the conservative reading the compiler implements. |
| A `const` whose value is computed. | `YEV3013`; part 06 §6.3. |
| A run-time meaning for `#Type` suffixes. | Part 06 §6.4; selecting a run-time type is Phase 2. |
| Integer values outside the 64-bit range. | `YEV3014` and `YEV1021`; part 06 §6.1 names the four bounds they refuse. |
| The Stable, Beta and Preview channels as a release process. | Part 26 §26.2; the compiler declares itself `nightly`, and `docs/VERSION.md` says so. |
| A second implementation checked against the suite. | The suite is written to be that contract; nothing else implements YEV. |

## How a reviewer can check this quickly

```bash
git clone https://github.com/Ibrahim35pe/YEV && cd YEV
cargo test                       # 127 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo run -- --version           # four identities
ls tests/conformance/cases | wc -l   # 154 files: 77 programs and 77 expectations
bash tools/run-examples.sh       # 6 examples
```

Three checks are worth trying to break, because they are the ones the earlier reviews
found broken: put a passing case on a negative side in
`docs/spec/conformance/README.md` (`cargo test --test conformance_map` fails); give one
code two messages, or one message two codes, in `compiler/src/lexer.rs` or
`compiler/src/resolver.rs` (`cargo test --test diagnostics_doc` fails); and change a
version line in `compiler/src/lib.rs` (`cargo test --test cli` fails).
