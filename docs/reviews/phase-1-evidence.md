# Phase 1 evidence: the specification baseline and the conformance harness

This is the resubmission of Phase 1, after the review in
[`phase-1.md`](phase-1.md) failed commit `02f9515` with ten defects. The review file is
committed unchanged. Everything below describes the commit that adds this file, and
every command in it was run on that commit before it was pushed.

The first table is the phase's requirements, each with the command that proves it.
The second is the review's ten defects and what changed for each. The third is what
this phase deliberately does not build, stated so no reader mistakes the phase for
more than it is.

## The requirements, and the command that proves each

| Requirement | Command | What it shows |
| --- | --- | --- |
| The conformance suite exists, runs under `cargo test`, and every case in it passes. | `cargo test --test conformance` | 2 tests: one runs all 52 programs and compares each with its `<name>.out` or `<name>.err`, the other fails when an expectation has no case. |
| Every rule in part 06 §6.1–§6.3 has at least one positive and one negative check, and a test fails if a rule has none. | `cargo test --test conformance_map` | 3 tests over [`docs/spec/conformance/README.md`](../spec/conformance/README.md): every rule has a row and no row names a rule part 06 does not state; every named case exists and sits on the side its own expectation belongs to (a positive side must point at a program that runs, a negative side at one that is rejected); every named test exists. No row uses a "none" escape. |
| The reserved-word list is enforced, and it is the specification's list. | `cargo test --test reserved_words` | 2 tests: the compiler's reserved words equal the §6.2 table read from part 06 itself, word for word in both directions; and every reserved-for-later word is rejected as a name with `YEV1010`. |
| `yev --version` reports the language version, the compiler version, the edition and the channel, and a test pins the exact output. | `cargo run -- --version`, `cargo test --test cli version_and_help_are_available` | `language 0.1`, `compiler 0.1.0`, `edition 2026`, `channel nightly`; [`docs/VERSION.md`](../VERSION.md) states what each identity promises, and what each channel promises (part 26 §26.2). |
| Continuous integration runs the conformance suite as its own step. | `.github/workflows/ci.yml:38`, `Run the conformance suite` | A red suite is a red step, not a generic test failure. |
| Diagnostics are data: every code is documented, no code is stale, and one code never carries two conditions. | `cargo test --test diagnostics_doc` | 5 tests: every code the compiler raises is documented; no documented code is stale; every code keeps its phase's prefix; one code gets one message, read occurrence by occurrence, in a file and across files; and a test of the detector itself, which proves the check notices two conditions under one code. |
| The lexical surface of part 06 is implemented. | `cargo test --test conformance` | 52 cases cover comments, keywords, every literal form, multi-line text, the escapes, Unicode names and case sensitivity. |
| `let` is immutable, `var` is mutable, a parameter is bound once, `const` binds a literal. | `cargo test --test conformance` | `let_reassignment` → `YEV3010`; `var_reassignment` runs; `parameter_is_bound_once` → `YEV3011`; `const_binding` runs; `const_reassignment` → `YEV3012`; `const_not_a_literal` → `YEV3013`. |
| The decisions that block the lexical freeze are answered and written into part 06. | part 06 §6.1–§6.3, [`OPEN-QUESTIONS.md`](../spec/OPEN-QUESTIONS.md) | Q-12 is closed (English keywords, names in any language) and written into §6.2; Q-05 is open, and the conservative reading is written into §6.1 and pinned by `arabic_identifiers` and `emoji_is_not_a_letter`. |
| Formatting and linting are clean. | `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` | Both exit zero. |

The whole suite as CI runs it:

```console
$ cargo test
98 unit tests, 10 CLI tests, 2 conformance tests, 3 map tests, 2 reserved-word tests,
5 diagnostics-document tests, 3 example tests and 1 doctest: 124 tests, all passing.
```

## The ten defects the review found, and what changed

| # | Defect | Fix |
| --- | --- | --- |
| 1 | Float suffixes were never range-checked, though §6.1 said they must be. | `compiler/src/lexer.rs` checks a fractional literal against the range of the type its suffix names: `70000.0#Float16` and `1e39#Float32` are rejected with `YEV1015`. Cases: `float_suffix_does_not_fit`, and `literal_suffixes` proves `70000.0#Float32` is accepted. |
| 2 | `-128#Int8` was rejected, so the lowest value of every signed type was unwritable. | The check is on the magnitude, because the sign is a separate token: a signed type accepts its own lowest value's magnitude. `literal_suffixes` prints `-128#Int8`. §6.1 says why, and says that the signed value's range is the type checker's question (Phase 2). |
| 3 | `Byte` was accepted as a numeric suffix although part 07 §7.1 classes it as raw data. | Removed from the suffix table, so `1#Byte` is `YEV1016`. Part 06 §6.1 and `docs/grammar.md` now say that `Byte`, `Bytes` and `Buffer` are raw data and cannot be literal types. Case: `byte_is_not_numeric`. |
| 4 | Part 06 §6.4 still said float suffixes were not implemented. | The row now states what exists: separators, `#Type` suffixes checked against the type's range, and that a float literal must be finite. Two rows were added for literal suffixes and for `const`. |
| 5 | The evidence claimed a criterion the phase had rewritten instead of met: four rules had no case on one side. | All eleven rules now have a real check on both sides, with no `none` anywhere. That required three things the earlier commit dodged: `const` is implemented (so YEV-LEX-10 has a positive case), the reader reports a file that is not UTF-8 with its own code `YEV1009` (so YEV-LEX-01 has a negative case), and YEV-LEX-08 is checked by `compiler/tests/reserved_words.rs` against the specification's own table. |
| 6 | The diagnostics test could not detect one code used for two conditions inside one file. | Rewritten to read every occurrence of a code, not the first, and to flatten format placeholders so one format string compares equal to itself. It found two real violations in the new lexer code (one code, two messages for `YEV1017` and for `YEV1015`), which were split into separate codes. A test of the detector (`two_conditions_under_one_code_are_noticed`) fails if the check stops noticing. |
| 7 | A float too large for a 64-bit float became `inf` silently, and the documented code could never fire. | The lexer rejects a non-finite value with `YEV1003`, which now fires: `float_too_large` holds a 400-digit literal. Long literals are abbreviated in the message. |
| 8 | The map's negative side for YEV-LEX-04 was a program that passes, and the test could not tell the sides apart. | The map names each check as `case:` or `test:`, and the test requires a `.out` on a positive side and a `.err` on a negative side. YEV-LEX-04's negative check is now `missing_separator`, a program that must be rejected. Verified by putting a passing case back on a negative side: the test fails with the case's name. |
| 9 | `UInt64` and `UInt128` were capped at `i64::MAX`, recorded only in a code comment. | The limit is now a diagnostic, `YEV1020`, which says the value fits the type but that this compiler holds integer literals in 64 bits; `YEV1021` covers a literal beyond 128 bits. Both are documented in `docs/diagnostics.md` and stated in part 06 §6.1 and §6.4. Case: `wide_integer_suffix`. |
| 10 | Part 26 §26.2 was claimed as implemented and nothing implemented it. | The compiler now declares its channel: `yev --version` prints `channel nightly`, `docs/VERSION.md` states what each of the four channels promises, and the CLI test pins four lines. ROADMAP's Phase 1 line now says what is implemented (§26.2 as a declaration) and where the release process itself belongs (Phase 13). The evidence has a row for it, above. |

## What this phase deliberately does not build

| Not built | Why, and where it is recorded |
| --- | --- |
| Controlled interpolation in text literals | Not implemented. Part 06 §6.4 records the gap; the rest of the text surface is frozen so interpolation can be added without changing it. |
| Unicode normalization and the confusable warning (YEV-LEX-03) | Q-05 is the author's decision and is still open. The compiler normalizes nothing and reports nothing, and §6.1 says so. |
| A `const` whose value is computed | A `const` must be initialized with a literal (`YEV3013`). The constant-expression evaluator arrives with the type system in Phase 2, and part 06 §6.3 says so. |
| A runtime meaning for `#Type` suffixes | The suffix is lexed, its name checked against part 07 §7.1, and the value checked against the type's range. Selecting a run-time type is Phase 2; §6.4 says so. |
| Integer literals wider than 64 bits (128 with a suffix) | `YEV1020` and `YEV1021` refuse them with a message that says why, rather than truncating or wrapping. 128-bit types are Phase 2. |
| The Stable, Beta and Preview channels as a release process | The compiler declares itself `nightly` (part 26 §26.2). Running four channels is release management, which is Phase 13. |
| A second implementation checked against the suite | The suite is written to be that contract; no second implementation exists yet. That is Phase 13's self-hosting work. |

## How a reviewer can check this quickly

```bash
git clone https://github.com/Ibrahim35pe/YEV && cd YEV
cargo test                       # 124 tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo run -- --version           # four identities, the last is the channel
ls tests/conformance/cases | wc -l   # 104 files: 52 programs and 52 expectations
bash tools/run-examples.sh       # 6 examples
```

Two checks are worth trying to break, because they are the ones the last review
found broken: put a passing case on a negative side in
`docs/spec/conformance/README.md` (`cargo test --test conformance_map` must fail), and
give one code two messages in `compiler/src/lexer.rs`
(`cargo test --test diagnostics_doc` must fail).
