# Phase 1, round 12: `UInt128`'s own maximum, and a test that holds every suffix to its type

Reviewed commit: `0cefd80`, "Phase 1 resubmission 11: UInt128 keeps its own maximum
in the range message". This review answers
[`phase-1-round11.md`](phase-1-round11.md). It was written by an independent task
that built nothing in this phase and took nothing in the evidence file on trust.
Every number, message and console line below comes from running the commands on a
fresh clone of `0cefd80`, with a toolchain I installed myself.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD
0cefd80d4ea15ef165cf15ddf8167f51c8c69c71
$ git rev-parse origin/main
0cefd80d4ea15ef165cf15ddf8167f51c8c69c71
$ rustc --version && cargo --version
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
$ cargo fmt --all -- --check                  # exit 0, no output
$ cargo clippy --all-targets -- -D warnings    # exit 0, "Finished `dev` profile"
$ cargo test                                   # 129 passed, 0 failed
$ cargo test --test conformance                # 2 passed
$ ls tests/conformance/cases | wc -l           # 166
$ bash tools/run-examples.sh                   # 6 examples passed
```

`cargo test` breaks down as 101 unit tests, 1 `bound_table` test, 10 CLI tests, 2
conformance tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2
reserved-word tests and 1 doctest: 129, which is the number the evidence states. The
case directory holds 166 files: 82 `.yev` programs, one `.notutf8` program (83
programs) and 83 expectations (60 `.err`, 23 `.out`), which is the "83 programs, 83
expectation files" the evidence states.

The CI run named in the submission,
<https://github.com/Ibrahim35pe/YEV/actions/runs/51704172032>, has `head_sha`
`0cefd80d4ea15ef165cf15ddf8167f51c8c69c71` and concludes `success`. The API reports
every step as `success`, including `Run the conformance suite` and `Run the examples
against their expected output`.

## The round-eleven defect is closed, and closed at the root

`compiler/src/lexer.rs:589-595` now stores an integer type's maximum as a `u128`
instead of an `i128`, and `:617-627` fills every row from the Rust type of the same
width, so `UInt128` gets `u128::MAX` rather than `i128::MAX as u128`. The checker at
`compiler/src/resolver.rs:465-472` compares a non-negative value in that width
(`signed >= 0 && signed as u128 > max`), so the comparison and the message now read
the same number. `tests/conformance/cases/uint128_lower_bound.err:4` pins the
corrected text:

```console
$ cargo run -- run tests/conformance/cases/uint128_lower_bound.yev
error[YEV3015]: the value `-1` does not fit in `UInt128`, which holds 0 to 340282366920938463463374607431768211455
```

## Every integer suffix's message, measured on the binary

I wrote one program per end of each type and ran the built binary. The message, not
only the code, is what I read:

| Type | Value past the end | Code | Range the message states |
| --- | --- | --- | --- |
| `Int8` | `-129#Int8` / `128#Int8` | `YEV3015` / `YEV3015` | `-128 to 127` / `-128 to 127` |
| `Int16` | `-32769#Int16` / `32768#Int16` | `YEV3015` / `YEV3015` | `-32768 to 32767` / `-32768 to 32767` |
| `Int32` | `-2147483649#Int32` / `2147483648#Int32` | `YEV3015` / `YEV3015` | `-2147483648 to 2147483647` / the same |
| `Int64` | `-9223372036854775809#Int64` / `9223372036854775808#Int64` | `YEV3014` / `YEV3014` | the 64-bit range, in the `YEV3014` message |
| `Int128` | `-170141183460469231731687303715884105729#Int128` / `170141183460469231731687303715884105728#Int128` | `YEV1021` / `YEV1021` | refused by the lexer, before a suffix is read |
| `UInt8` | `-1#UInt8` / `256#UInt8` | `YEV3015` / `YEV3015` | `0 to 255` / `0 to 255` |
| `UInt16` | `-1#UInt16` / `65536#UInt16` | `YEV3015` / `YEV3015` | `0 to 65535` / `0 to 65535` |
| `UInt32` | `-1#UInt32` / `4294967296#UInt32` | `YEV3015` / `YEV3015` | `0 to 4294967295` / `0 to 4294967295` |
| `UInt64` | `-1#UInt64` / `18446744073709551615#UInt64` | `YEV3015` / `YEV3014` | `0 to 18446744073709551615`; the upper end refused as too wide for this compiler |
| `UInt128` | `-1#UInt128` / `340282366920938463463374607431768211455#UInt128` | `YEV3015` / `YEV1021` | `0 to 340282366920938463463374607431768211455`; the upper end refused by the lexer |

Every `YEV3015` message the compiler can produce states the real range of the type it
names, at both ends and with the sign shown in the value. The four ends that produce
`YEV3014` or `YEV1021` are the four bounds part 06 §6.1 names as refused before the
suffix check, and the table in part 06 says so for each of them. `Int128` has no
`YEV3015` at either end because no literal can reach one: its digits would have to be
past a signed 128-bit integer, which the lexer refuses first with `YEV1021`, and that
is the `Int128` row's stated behaviour. Nothing prints a wrong range, which is what
the round-eleven defect was.

The accepted ends hold too: `-128#Int8`, `-32768#Int16`, `-2147483648#Int32`,
`-9223372036854775808#Int64`, `0#UInt8` through `0#UInt128` and the highest value of
each 8-, 16- and 32-bit type all run and print the value they were given.

## The new test bites

`compiler/src/lexer.rs:973-999`, `integer_suffixes_hold_their_types_ranges`, compares
all ten integer rows against `i8::MIN as i128, i8::MAX as u128` and so on. I broke the
table in a scratch copy of the clone, twice, and ran it:

| Change | Result |
| --- | --- |
| `UInt128`'s maximum put back to `i128::MAX as u128` (the round-eleven bug) | fails: `left: (0, 170141183460469231731687303715884105727)`, `right: (0, 340282366920938463463374607431768211455)` |
| `Int16`'s maximum changed to `32766` | fails: `left: (-32768, 32766)`, `right: (-32768, 32767)` |

The first break also fails the conformance suite, which is the second net under it:

```console
uint128_lower_bound: message "the value `-1` does not fit in `UInt128`, which holds 0 to 170141183460469231731687303715884105727" (expected "the value `-1` does not fit in `UInt128`, which holds 0 to 340282366920938463463374607431768211455")
```

So the test fails on the exact defect this round was about, on a different row, and
the expectation file fails with it. Neither is a test that cannot fail.

## The table, the cases and the binary agree on every row

`compiler/tests/bound_table.rs` reads the fourteen-row table at
`docs/spec/06-lexical-structure.md:83-98` and checks each of its 43 claims against the
case files (the value appears in the program; an accepting case has a `.out`; a
refusing case's `.err` states the code the cell names). It passes. The conformance
suite runs every one of those cases through `yev::run` and compares code, line, column,
message and output, and it passes. I also ran the boundary programs myself, above, so
the three agree by measurement and not only by test.

`grep -c 'Lowest value' docs/spec/06-lexical-structure.md` prints `1`, so the table is
still the one place in part 06 that names the bound cases. `docs/spec/06-lexical-structure.md:67-79`
names the four bounds this compiler refuses before the suffix check, and each is the
code the binary gives. `docs/diagnostics.md:116-117` describes `YEV3015` and `YEV3014`
with the messages the binary prints, and the diagnostics-document test passes.

## Stubs, declared gaps and the evidence file

`grep -rn -E 'todo!|unimplemented!|#\[ignore\]' compiler/ tests/ tools/ .github/` finds
nothing. The conformance runner reads the case files and calls `yev::run`; it holds no
stored answers and skips no case (`compiler/tests/conformance.rs:75-215`), and the two
tests that guard the directory pass. The bound-table test reads part 06 and the case
files at run time.

The declared gaps are honest, each measured on this binary:

- `print("a {x} b");` prints `a {x} b`, so interpolation is not implemented.
- `const k = 1 + 2;` is `YEV3013` at 1:7, with the message the evidence describes.
- `print(1#Int8 + 300);` prints `301`, so a suffix does not select a run-time type.
- `let cafe = 1; let café = 2; print(cafe + café);` prints `3`, so no normalization
  happens and the two names are distinct.
- `18446744073709551615#UInt64` is `YEV3014` and
  `340282366920938463463374607431768211455#UInt128` is `YEV1021`, so integer values
  outside the 64-bit range are not built.

The evidence file is rows of requirement, command and result, and ends with the
reproduction block. It keeps no summary or completeness sentence: the only
completeness wording is inside the two rows that name the test which checks them
("Every claim in that table held against the case files", "Every integer suffix's
range, held to its type"), and `all` appears only inside `cargo fmt --all` and
`cargo clippy --all-targets`. Every row I could run I ran, and each matches: `YEV1010`
at 2:5, `YEV3010` at 3:1, `YEV3011` at 3:5, `YEV3012` at 2:1, `YEV3013` at 2:7,
`YEV3014` at 3:8 for `int64_below_minimum`, the `YEV3015` messages for
`uint128_lower_bound` and `float16_negative_upper_bound`, `var_reassignment` printing
`11`, `const_binding` printing `4`, the four version identities, and
`.github/workflows/ci.yml:38` reading `- name: Run the conformance suite`.

## What I did not check

- The Arabic source drafts under `docs/spec/source/` line by line; part 06 was checked
  against the code, which is what the phase is judged on.
- The raw text of the CI job log; the API gives the run's and each step's conclusion,
  all `success`.
- The claim that every command in the evidence was run before the push; that is a
  claim about the builder's process, not about the repository.

## Observations that are not defects

- The hole round eleven recorded in `bound_table.rs` is still there: a cell replaced
  entirely by prose passes, because `claims()` skips a piece that does not start with a
  backtick and the `checked > 30` floor survives losing one claim. The table as it
  stands names both ends of all fourteen types, so nothing is missing today.
- `Int128` and `UInt128`'s highest ends, and `UInt64`'s highest end, cannot be reached
  by a literal, so those cells describe refusals by `YEV3014`/`YEV1021` rather than by
  `YEV3015`. Part 06 §6.1 states this, the table's own cells state it, and the binary
  matches. It lifts with the 128-bit types in Phase 2, as the table says.

## Verdict

The round-eleven defect is fixed at its source: the range table holds each type's own
maximum as an unsigned 128-bit value, the checker compares in the same width, and the
message for `UInt128` now states 340282366920938463463374607431768211455. Every
`YEV3015` message the compiler can produce states its type's true range at both ends.
The new unit test fails when the `UInt128` row is put back the way it was and when a
different row is changed, and the conformance case fails with it. The table, the cases
and the binary agree on all fourteen rows, fmt and clippy are clean, the suite is 129
passed on my own run with the counts the evidence states, the examples pass, nothing
is stubbed, the declared gaps are true of this binary, and the evidence carries no
summary sentence.

PASS
