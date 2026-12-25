# Phase 1: the requirement, the command, the result

The review this file answers is [`phase-1-round11.md`](phase-1-round11.md).

| Requirement | Command | Result |
| --- | --- | --- |
| A conformance suite that runs under `cargo test`. | `cargo test --test conformance` | `test result: ok. 2 passed`. 83 programs in `tests/conformance/cases/`, 83 expectation files. |
| A test that fails when a case has no expectation, or an expectation has no case. | `cargo test --test conformance every_expectation_belongs_to_a_case` | `test result: ok. 1 passed`. |
| Part 06 §6.1–§6.3 mapped to cases, checked by a test. | `cargo test --test conformance_map` | `test result: ok. 3 passed`. Table: `docs/spec/conformance/README.md`. |
| The reserved words of part 06 §6.2 held against the specification. | `cargo test --test reserved_words` | `test result: ok. 2 passed`. |
| A reserved word rejected as a name. | `cargo run -- run tests/conformance/cases/reserved_word_as_name.yev` | `error[YEV1010]` at 2:5, message names the word. |
| Four version identities, pinned by a test. | `cargo test --test cli version_and_help_are_available` | `test result: ok. 1 passed`. |
| The version report. | `cargo run -- --version` | `language 0.1`, `compiler 0.1.0`, `edition 2026`, `channel nightly`. |
| The conformance suite as a CI step of its own. | `.github/workflows/ci.yml:38` | `- name: Run the conformance suite`. |
| Documented diagnostic codes, checked against the compiler. | `cargo test --test diagnostics_doc` | `test result: ok. 6 passed`. Document: `docs/diagnostics.md`. |
| `let` bound once. | `cargo run -- run tests/conformance/cases/let_reassignment.yev` | `error[YEV3010]` at 3:1. |
| `var` assignable. | `cargo run -- run tests/conformance/cases/var_reassignment.yev` | prints `11`. |
| A parameter bound once. | `cargo run -- run tests/conformance/cases/parameter_is_bound_once.yev` | `error[YEV3011]` at 3:5. |
| `const` bound to a literal, and refused when assigned to. | `cargo run -- run tests/conformance/cases/const_binding.yev`, `cargo run -- run tests/conformance/cases/const_reassignment.yev` | prints `4`; `error[YEV3012]` at 2:1. |
| `const` with a computed initializer refused. | `cargo run -- run tests/conformance/cases/const_not_a_literal.yev` | `error[YEV3013]` at 2:7. |
| A suffixed literal checked against its type's upper bound. | `cargo test --test conformance` | Cases `int8_upper_bound`, `int16_upper_bound`, `int32_upper_bound`, `uint8_upper_bound`, `uint16_upper_bound`, `uint32_upper_bound`, `float16_upper_bound`, `float32_upper_bound`: `YEV3015`. |
| A suffixed literal checked against its type's lower bound. | `cargo test --test conformance` | Cases `int8_lower_bound`, `int16_lower_bound`, `int32_lower_bound`, `uint8_lower_bound`, `uint16_lower_bound`, `uint32_lower_bound`, `uint64_lower_bound`, `uint128_lower_bound`: `YEV3015`. |
| A literal below the lowest `Int64` refused. | `cargo run -- run tests/conformance/cases/int64_below_minimum.yev` | `error[YEV3014]` at 3:8. |
| One table of the bound cases in part 06 §6.1. | `grep -c 'Lowest value' docs/spec/06-lexical-structure.md` | `1`. |
| Every claim in that table held against the case files. | `cargo test --test bound_table` | `test result: ok. 1 passed`. |
| The maximum a `YEV3015` message states for `UInt128`. | `cargo run -- run tests/conformance/cases/uint128_lower_bound.yev` | `error[YEV3015]: the value `-1` does not fit in `UInt128`, which holds 0 to 340282366920938463463374607431768211455`. |
| Every integer suffix's range, held to its type. | `cargo test --lib integer_suffixes_hold_their_types_ranges` | `test result: ok. 1 passed`. |
| A negated float literal's message printing the value. | `cargo run -- run tests/conformance/cases/float16_negative_upper_bound.yev` | `error[YEV3015]: the value `-65505` does not fit in `Float16`, which holds -6.5504e4 to 6.5504e4`. |
| The accepted values at the ends of the narrower types. | `cargo test --test conformance` | Cases `literal_suffixes` and `negative_bounds` run and print their `.out` files. |
| A literal value outside the 64-bit range refused. | `cargo test --test conformance` | Cases `integer_too_large`, `int64_below_minimum`, `int128_below_int64`, `int128_maximum`, `uint128_above_int64`: `YEV3014`. |
| A literal magnitude beyond a signed 128-bit integer refused. | `cargo test --test conformance` | Cases `int128_minimum`, `uint128_maximum`: `YEV1021`. |
| Base literals, digit separators, exponents, multi-line text, the escapes, comments, documentation comments, Unicode names, case sensitivity. | `cargo test --test conformance` | Cases `number_bases`, `float_forms`, `exponent_forms`, `multiline_text`, `escapes`, `print_text`, `comments`, `doc_comments`, `arabic_identifiers`, `case_sensitive`. |
| Q-12 recorded in part 06. | `sed -n '/The language of the keywords/,+5p' docs/spec/06-lexical-structure.md` | The paragraph records the author's decision of 25 December 2026. |
| Q-05 recorded as open, with the reading the compiler implements. | `sed -n '/YEV-LEX-03/,+12p' docs/spec/06-lexical-structure.md` | The paragraph records no normalization and no confusable error, and that Q-05 stays open. |
| Formatting. | `cargo fmt --all --check` | exit 0. |
| Linting. | `cargo clippy --all-targets -- -D warnings` | exit 0. |
| The suite as CI runs it. | `cargo test` | `129 passed; 0 failed` across the test binaries. |

## Not built in this phase

| Item | Where it is recorded |
| --- | --- |
| Controlled interpolation in text literals. | Part 06 §6.4. |
| Unicode normalization and the confusable warning. | Q-05 in `docs/spec/OPEN-QUESTIONS.md`; part 06 §6.1. |
| A `const` whose value is computed. | `YEV3013`; part 06 §6.3. |
| A run-time meaning for `#Type` suffixes. | Part 06 §6.4; Phase 2. |
| Integer values outside the 64-bit range. | `YEV3014`, `YEV1021`; part 06 §6.1. |
| The Stable, Beta and Preview channels as a release process. | Part 26 §26.2; `docs/VERSION.md`. |
| A second implementation of YEV. | The suite is written as the contract for one. |

## Reproduction

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ cargo test
$ cargo clippy --all-targets -- -D warnings
$ cargo fmt --all --check
$ cargo run -- --version
$ ls tests/conformance/cases | wc -l
$ bash tools/run-examples.sh
```
