# Phase 1 evidence: the specification baseline and the conformance harness

This is the sixth resubmission of Phase 1. The first review
([`phase-1.md`](phase-1.md)) failed commit `02f9515` with ten defects; the second
([`phase-1-round2.md`](phase-1-round2.md)) failed `70d879c` with seven; the third
([`phase-1-round3.md`](phase-1-round3.md)) failed `0ed9f57` with six; the fourth
([`phase-1-round4.md`](phase-1-round4.md)) failed `fd6cb85` with one; the fifth
([`phase-1-round5.md`](phase-1-round5.md)) failed `61223e0` with two; the sixth
([`phase-1-round6.md`](phase-1-round6.md)) failed `32de8ae` with four. All six verdict
files are in `docs/reviews/` and were written by the reviewer, unchanged. Everything below describes the commit that
adds this file, and every command in it was run on that commit before it was pushed.

## The requirements, and the command that proves each

| Requirement | Command | What it shows |
| --- | --- | --- |
| The conformance suite exists, runs under `cargo test`, and every case passes. | `cargo test --test conformance` | 2 tests: one runs all 74 programs and compares each with its `<name>.out` or `<name>.err`, the other fails when an expectation has no case. |
| Every rule in part 06 §6.1–§6.3 has a positive and a negative check, and a test fails if a rule has none. | `cargo test --test conformance_map` | 3 tests over [`docs/spec/conformance/README.md`](../spec/conformance/README.md): every rule has a row and no row names a rule part 06 does not state; every named case exists and sits on the side its own expectation belongs to; every named test exists. No row uses a "none" escape. |
| The reserved-word list is enforced, and it is the specification's list. | `cargo test --test reserved_words` | 2 tests: the compiler's reserved words equal the §6.2 table read from part 06 itself, both directions; every reserved-for-later word is rejected as a name with `YEV1010`. |
| `yev --version` reports the language version, the compiler version, the edition and the channel, and a test pins the exact output. | `cargo test --test cli version_and_help_are_available` | The test compares the whole of stdout with `language 0.1`, `compiler <crate version>`, `edition 2026`, `channel nightly`, character for character. [`docs/VERSION.md`](../VERSION.md) says what each identity and each channel promises. |
| Continuous integration runs the conformance suite as its own step. | `.github/workflows/ci.yml:38`, `Run the conformance suite` | A red suite is a red step, not a generic test failure. |
| Diagnostics are data: every code documented, none stale, one code per condition, and every stated exception listed. | `cargo test --test diagnostics_doc` | 6 tests: every code the compiler raises is documented; no documented code is stale (retired codes are marked as retired); every code keeps its phase's prefix; one code never carries two messages, read occurrence by occurrence; one message never carries a set of codes other than exactly one group in the document's table of code pairs, read from the table's Codes column; and a test of the detector itself, so the check cannot stop noticing. |
| The lexical surface of part 06 is implemented. | `cargo test --test conformance` | 74 cases cover comments, keywords, every literal form including exponents, multi-line text, the escapes, Unicode names and case sensitivity. |
| `let` immutable, `var` mutable, a parameter bound once, `const` bound to a literal. | `cargo test --test conformance` | `let_reassignment` → `YEV3010`; `var_reassignment` runs; `parameter_is_bound_once` → `YEV3011`; `const_binding` runs; `const_reassignment` → `YEV3012`; `const_not_a_literal` → `YEV3013`. |
| The 64-bit integer range is exact, including its lowest value, and every bound that is not writable is named. | `cargo test --test conformance` | `integer_bounds` prints `9223372036854775807` and `-9223372036854775808`; `int64_minimum` prints the lowest value with a suffix and without one; `literal_suffixes` writes `Int8`'s lowest value and `UInt8`'s highest. Four bounds are refused, each with its own case: `UInt64`'s highest and `Int128`'s highest with `YEV3014` (`wide_integer_suffix`, `int128_maximum`), `Int128`'s lowest and `UInt128`'s highest with `YEV1021` (`int128_minimum`, `uint128_maximum`); `integer_too_large`, `int128_below_int64` and `uint128_above_int64` pin the two ranges themselves. Part 06 §6.1 lists the same four bounds in a table. |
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
| 2 | The spec, the evidence and the commit message claimed `1e39#Float32` was rejected, but YEV had no exponent form. | The exponent form is implemented, not dropped: `1e3`, `1E3`, `1.5e2`, `2e-2`, with `YEV1023` for an exponent with no digits, and the exponent makes the literal a float so an integer suffix is `YEV1022`. Part 06 §6.1 and `docs/grammar.md` state the form. Cases: `exponent_forms`, `exponent_does_not_fit` (`1e39#Float16` → `YEV3015`), `exponent_too_large` (`1e400` → `YEV1003`), `bad_exponent`. |
| 3 | `-9223372036854775808#Int64` was rejected, so the lowest 64-bit value was unwritable. | Integer literals are held in 128 bits, so the literal `9223372036854775808` exists and the minus applies to it; a literal whose value falls outside −9223372036854775808 to 9223372036854775807 is refused (`YEV3014`), and the interpreter folds a negated literal before narrowing. `integer_bounds` now writes both bounds directly instead of `-…807 - 1`, and `int64_minimum` proves it with and without a suffix. |
| 4 | The range message printed a base-prefixed literal's raw digits, so `0x100#UInt8` reported `100`. | The message prints the value the literal denotes, so `0x100#UInt8` reports `256`, which is what `based_literal_suffix_does_not_fit.err` records. Printing the value rather than the source text is the choice: a message that says `100` about a literal worth 256 is the contradiction the review found. |
| 5 | Part 06 §6.4's keyword row omitted `const`. | The row lists `let`, `var`, `const`, `fn`, `return`, `if`, `else`, `while`, `true`, `false`. |
| 6 | The CLI test never asserted a version value, though three documents said it pinned the exact output. | The test now compares the whole of stdout with the four exact lines, including the crate version. A change to any identity fails it. |
| 7 | `docs/diagnostics.md` rule 3 was contradicted by three code pairs the test could not see. | Rule 3 was restated and the document gained a table of code pairs with why each exists; the round-three review then found that table incomplete, which is defect 1 above. |

The earlier ten defects stay fixed; this commit does not reopen any of them. Two codes
were retired in the process: `YEV1004` (the 64-bit literal limit, now `YEV3014` where
the sign is known) and `YEV1020` (a value that fits its type but not the compiler,
which is the same condition as `YEV3014`). Both are marked retired in the document,
and the document test refuses a retired code that is not marked.

## The six defects round three found, and what changed

| # | Defect | Fix |
| --- | --- | --- |
| 1 | The table of code pairs omitted `YEV4006`/`YEV4007`, and the test could not see it: one branch compared sets with `all` and could never hold, and the fallback accepted any code mentioned anywhere in the table. | The table now lists every code of each message as one group, and it has a row for the group `YEV3005`, `YEV4006`, `YEV4007`. The test reads only the Codes column, requires that each listed group reports exactly one message, and requires that every message with more than one code is exactly one listed group. Verified by deleting `YEV4007` from the row: the test fails. Rule 3 no longer claims that a condition only one phase can see never gets a second code, because two run-time codes share one message. |
| 2 | Part 06 §6.3 said the bootstrap compiler still lets a `let` be reassigned. | The paragraph now states what the compiler does: `YEV3010` for a `let`, `YEV3011` for a parameter, and the three conformance cases that pin it. |
| 3 | `OPEN-QUESTIONS.md` Q-01 said "decided; not yet implemented", with the same false statement. | Q-01's state of the work now says decided and implemented, names the commit and the codes, and lists the cases that keep it pinned. |
| 4 | Part 28 listed the closed Q-01 among the questions the specification has not settled. | Q-01 is removed from that list and recorded as closed; the list now names Q-05, Q-07 and Q-09. |
| 5 | This file said "a table of the four pairs" and listed six. | The sentence is gone: the document's table is described by what it does, and the count is not restated. |
| 6 | `Int128`'s lowest value was unwritable, against the magnitude rule in §6.1. | The limit is stated instead of implied, and defect 1 of round four showed that first statement was still too narrow. §6.1 now states both limits completely: a value a program can hold is a 64-bit signed integer, so a literal outside that range is refused (`YEV3014`) even when its suffix type would hold it, and a magnitude beyond a signed 128-bit integer is refused by the lexer (`YEV1021`). The cases `integer_too_large`, `wide_integer_suffix`, `int128_below_int64`, `int128_minimum` and `uint128_maximum` pin every bound the paragraph names. |

## The one defect round four found, and what changed

| # | Defect | Fix |
| --- | --- | --- |
| 1 | §6.1 said only `Int128`'s lowest value was unwritable and that "every other bound of every implemented type is writable". False: `18446744073709551615#UInt64` is `YEV3014` and `UInt128`'s maximum is `YEV1021`. | The two limits are now stated in §6.1, with a table of the four bounds they refuse: a literal's value has to lie within −9223372036854775808 to 9223372036854775807 (`YEV3014`), and its digits have to fit a signed 128-bit integer (`YEV1021`). Each of the four has its own case: `wide_integer_suffix`, `int128_maximum`, `int128_minimum`, `uint128_maximum`, and `integer_too_large`, `int128_below_int64` and `uint128_above_int64` pin the ranges. `YEV3014`'s message was rewritten so it is true for a negative literal too, which the old "write it with a minus sign" was not. |

## The two defects the fifth review found, and what changed

| # | Defect | Fix |
| --- | --- | --- |
| 1 | This file said `int128_minimum` recorded "the one bound that is not writable yet". Four bounds are refused. | The requirement row names all four bounds with the case that pins each, and the table of what is not built says the same thing as §6.1. |
| 2 | §6.1 said a literal outside the 64-bit range is refused with `YEV3014`, which is not true of a magnitude beyond a signed 128-bit integer. | The bullet is scoped to values the lexer can hold, the second bullet covers the 128-bit magnitude, and a table lists exactly the four refused bounds and nothing else. The two cases the evidence claimed and the suite lacked are added: `int128_maximum` and `uint128_above_int64`. |

Every sentence in this file that claims completeness was then checked against the
binary, one at a time, by writing the value it names into a program and running it.

## The four defects round six found, and what changed

| # | Defect | Change |
| --- | --- | --- |
| 1 | The `Float32` range message stated a bound the compiler refused: `3.4028235e38#Float32` was rejected with a message naming 3.4028235e38 as the maximum. | The message states the bound the compiler accepts, 3.4028234663852886e38, and that literal is accepted while `3.4028235e38` is refused. Cases: `literal_suffixes` (accepts the exact bound) and `float32_upper_bound` (refuses one digit above it). |
| 2 | This file claimed there was no fifth verdict and that four verdict files existed. | Six verdict files exist; the paragraph names all six and says the reviewer wrote them. |
| 3 | `docs/VERSION.md` and part 26 said three identities; `--version` prints four. | Both say four, and part 26 §26.5 describes the four, the policy document and the test that pins the output. |
| 4 | **A compiler bug:** `128#Int8` ran, because the lexer checked the magnitude of a suffixed literal and could not see the sign, leaving every upper bound unguarded. | The range check moved out of the lexer and into the checker, which sees the sign: a literal's suffix type travels in the token and the AST, and the checker refuses a value outside the type's range with `YEV3015`, allowing `-128#Int8` and refusing `128#Int8`. `YEV1015` is retired. Both ends of every numeric type now have a case: `int8_upper_bound`, `int8_lower_bound`, `int16_upper_bound`, `int16_lower_bound`, `int32_upper_bound`, `int32_lower_bound`, `uint8_upper_bound`, `uint16_upper_bound`, `uint32_upper_bound`, `float16_upper_bound`, `float32_upper_bound`, and `literal_suffixes` for the values that must be accepted. |

## What this phase deliberately does not build

| Not built | Why, and where it is recorded |
| --- | --- |
| Controlled interpolation in text literals | Not implemented. Part 06 §6.4 records the gap. |
| Unicode normalization and the confusable warning (YEV-LEX-03) | Q-05 is the author's decision and is still open. The compiler normalizes nothing and reports nothing, and §6.1 says so. |
| A `const` whose value is computed | A `const` must be initialized with a literal (`YEV3013`); the constant-expression evaluator arrives with the type system. |
| A runtime meaning for `#Type` suffixes | The suffix is lexed, its name checked, and the value checked against the type's range. Selecting a run-time type is Phase 2. |
| Integer values outside the 64-bit range | A literal may hold 128 bits, but a value a program can compute with is a 64-bit signed integer, and a literal's digits have to fit a signed 128-bit integer. Exactly four bounds are therefore refused today: `UInt64`'s highest and `Int128`'s highest (`YEV3014`), and `Int128`'s lowest and `UInt128`'s highest (`YEV1021`). Every other bound is writable, and part 06 §6.1 lists the four in a table with the case that pins each. 128-bit types are Phase 2. |
| The Stable, Beta and Preview channels as a release process | The compiler declares itself `nightly` (part 26 §26.2). Running four channels is release management, Phase 13. |
| A second implementation checked against the suite | The suite is written to be that contract; no second implementation exists yet. |

## How a reviewer can check this quickly

```bash
git clone https://github.com/Ibrahim35pe/YEV && cd YEV
cargo test                       # 127 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo run -- --version           # four identities
ls tests/conformance/cases | wc -l   # 148 files: 74 programs and 74 expectations
bash tools/run-examples.sh       # 6 examples
```

Three checks are worth trying to break, because they are the ones the reviews found
broken: put a passing case on a negative side in
`docs/spec/conformance/README.md` (`cargo test --test conformance_map` must fail); give
one code two messages in `compiler/src/lexer.rs`, or one message two codes
(`cargo test --test diagnostics_doc` must fail); and change a version line in
`compiler/src/lib.rs` (`cargo test --test cli` must fail).
