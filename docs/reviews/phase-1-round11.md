# Phase 1, round 11: one table of bounds, held by a test that bites, and a message that states the wrong range

Reviewed commit: `cb11433`, "Phase 1 resubmission 10: one bound table in part 06,
held against the cases". This review answers
[`phase-1-round10.md`](phase-1-round10.md). It was written by an independent task
that built nothing in this phase and took nothing in the evidence file on trust.
Every number, table cell and console line below comes from running the commands on
a fresh clone of `cb11433`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD
cb11433d026b8b50b6f7a9b18083746012697f12
$ rustc --version && cargo --version
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
$ cargo fmt --all -- --check                  # exit 0, no output
$ cargo clippy --all-targets -- -D warnings    # exit 0, "Finished `dev` profile"
$ cargo test                                   # 128 passed, 0 failed
$ cargo test --test conformance                # 2 passed
$ ls tests/conformance/cases | wc -l           # 166
$ bash tools/run-examples.sh                   # 6 examples passed
$ bash tools/check.sh                          # "All checks passed."
```

`cargo test` breaks down as 100 unit tests, 1 `bound_table` test, 10 CLI tests, 2
conformance tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2
reserved-word tests and 1 doctest, which is the 128 the evidence states. The case
directory holds 166 files: 82 `.yev` programs, one `.notutf8` program (83 programs)
and 83 expectations (60 `.err`, 23 `.out`), which is the "83 programs, 83 expectation
files" the evidence states.

The CI run named in the submission,
<https://github.com/Ibrahim35pe/YEV/actions/runs/51702828289>, is on `cb11433` and
concludes `success`; the API reports every step as `success`, including `Run the
conformance suite` and `Run the examples against their expected output`.

## The two round-ten defects are closed

**1. The first list is gone.** The paragraph at
`docs/spec/06-lexical-structure.md:45-51` no longer enumerates cases; it says the
cases "are named once, in the table at the end of this section".
`grep -c 'Lowest value' docs/spec/06-lexical-structure.md` prints `1`.

**2. The second list is replaced by the table.** `:83-98` is now one table with a row
for each of the fourteen numeric types of part 07 §7.1 and a cell for each end, and
the stale sentence that stopped at `uint32_upper_bound` is gone. No other place in
part 06 names a case that pins a bound: the only other case names in the part are
`let_reassignment`, `var_reassignment` and `parameter_is_bound_once` at `:158-159`,
which pin reassignment, not a bound.

## The table, checked against the case files and against the binary

The table states 43 claims. `compiler/tests/bound_table.rs` reads them and checks
each against the case files, and I checked them independently against the built
binary, one program per bound. The accepted ends run and print the value; the refused
ends give the code the table names:

| Row | Lowest end, as I measured it | Highest end, as I measured it |
| --- | --- | --- |
| `Int8` | `-128#Int8` prints `-128`; `-129#Int8` is `YEV3015` at 1:8 | `127#Int8` prints `127`; `128#Int8` is `YEV3015` at 1:7 |
| `Int16` | `-32768#Int16` prints; `-32769#Int16` is `YEV3015` | `32767#Int16` prints; `32768#Int16` is `YEV3015` |
| `Int32` | `-2147483648#Int32` prints; `-2147483649#Int32` is `YEV3015` | `2147483647#Int32` prints; `2147483648#Int32` is `YEV3015` |
| `Int64` | `-9223372036854775808#Int64` prints; `-9223372036854775809#Int64` is `YEV3014` at 1:8 | `9223372036854775807` prints; `9223372036854775808` is `YEV3014` at 1:7 |
| `Int128` | `-170141183460469231731687303715884105728#Int128` is `YEV1021`; `-170141183460469231731687303715884105727#Int128` is `YEV3014` | `170141183460469231731687303715884105727#Int128` is `YEV3014` |
| `UInt8` | `-1#UInt8` is `YEV3015`; `0xFF#UInt8` prints `255` | `0x100#UInt8` and `256#UInt8` are `YEV3015` |
| `UInt16` | `-1#UInt16` is `YEV3015` | `65535#UInt16` prints; `65536#UInt16` is `YEV3015` |
| `UInt32` | `-1#UInt32` is `YEV3015` | `4294967295#UInt32` prints; `4294967296#UInt32` is `YEV3015` |
| `UInt64` | `-1#UInt64` is `YEV3015` | `18446744073709551615#UInt64` is `YEV3014` |
| `UInt128` | `-1#UInt128` is `YEV3015` | `340282366920938463463374607431768211455#UInt128` is `YEV1021`; `9223372036854775808#UInt128` is `YEV3014` |
| `Float16` | `-65504.0#Float16` prints; `-65505.0#Float16` is `YEV3015`, and its message prints `-65505` | `65504.0#Float16` prints; `65505.0#Float16` and `70000.0#Float16` are `YEV3015` |
| `Float32` | `-3.4e38#Float32` prints; `-3.5e38#Float32` is `YEV3015` | `70000.0#Float32` prints; `3.4028235e38#Float32` is `YEV3015` |
| `Float64` | `1e309#Float64` is `YEV1003`, before the suffix is read | the same |
| `Decimal` | `1e309#Decimal` is `YEV1003`, before the suffix is read | the same |

So every claim in the table holds against the case files and against the compiler.
The `Float64` and `Decimal` rows are the only two without a case, and the reason they
give is true of the binary, which I ran. What the table's own test does not check, and
I did, is whether each named case says something true about its type. One of them does
not: the defect below.

## `bound_table.rs` bites

I broke the table in a scratch copy of the clone, one change at a time, and ran
`cargo test --test bound_table` after each. Each change was reverted before the next.

| Change I made to the table | Result |
| --- | --- |
| `Int8` lowest: `YEV3015` changed to `YEV3014` | fails at `bound_table.rs:121`: "`int8_lower_bound` is named as refusing with `YEV3014`" |
| `Int8` lowest: case renamed to `int8_lower_bound_absent` | fails at `:103`: "case `int8_lower_bound_absent` does not exist" |
| `int8_lower_bound.err` deleted | fails at `:85`: "cannot read ... `int8_lower_bound.err`" |
| `literal_suffixes.out` deleted | fails at `:111`: "`literal_suffixes` is named as accepting `127#Int8` but has no .out" |
| `Int8` highest: `127#Int8` changed to `126#Int8` | fails at `:105`: "case `literal_suffixes` does not contain `126#Int8`" |
| the table header changed | fails at `:46`: "the bound table is gone from part 06" |
| the `Int16` row deleted | fails at `:137`: "the bound table has no row for Int16" |
| all fourteen rows deleted | fails at `:46` |

The three breaks that round ten's failure was about (wrong code, missing case,
missing expectation) each fail, and so do a wrong value, a missing row and a missing
table.

One hole I found that is not a defect against this commit: if a cell is replaced by
prose, for example `Int8`'s lowest cell with `no case at this end`, the test still
passes. `claims()` at `bound_table.rs:51-80` skips any piece that does not start with
a backtick, and the `checked > 30` floor at `:131` still holds after one claim is
dropped. A future edit could therefore remove a claim from a cell and leave the table
describing less without failing. The table as it stands names both ends of all
fourteen types, so nothing is missing today.

## `int64_below_minimum` exists and expects what the table says

`tests/conformance/cases/int64_below_minimum.yev:3` is
`print(-9223372036854775809#Int64);` and `:err` says `code: YEV3014`, `line: 3`,
`column: 8`, which is what the table's `Int64` lowest cell states and what the binary
prints. The case runs inside `cargo test`, and the map at
`docs/spec/conformance/README.md:37` and the evidence at
`docs/reviews/phase-1-evidence.md:23` and `:28` both name it.

## Stubs, declared gaps and the evidence file

`grep -rn -E 'todo!|unimplemented!|#\[ignore\]' compiler/ tests/ tools/` finds
nothing. The conformance runner calls `yev::run` on every case and compares the code,
the line, the column, the message and the output (`compiler/tests/conformance.rs:165-215`),
and the two tests that guard the directory pass. The bound-table test reads part 06
and the case files, not a stored answer.

The declared gaps are honest, each measured on the binary:

- `print("a {x} b");` prints `a {x} b`, so interpolation is not implemented.
- `const k = 1 + 2;` is `YEV3013` at 1:7, and the message says the computed value
  arrives with the type system.
- `print(1#Int8 + 300);` prints `301`, so a suffix does not select a run-time type.
- `let cafe = 1; let café = 2; print(cafe + café);` prints `3`, so no normalization
  happens and the two names are distinct.
- `18446744073709551615#UInt64` is `YEV3014` and
  `340282366920938463463374607431768211455#UInt128` is `YEV1021`, so integer values
  outside the 64-bit range are not built.

The evidence file is a table of requirement, command and result. It ends with the
reproduction block and keeps no summary sentence: the only completeness wording is
the row at `:25`, "Every claim in that table held against the case files", which names
the test that checks it, and `all` appears only inside `cargo fmt --all` and
`cargo clippy --all-targets`. Every row I could run I ran: the positions `YEV1010` at
2:5, `YEV3010` at 3:1, `YEV3011` at 3:5, `YEV3012` at 2:1, `YEV3013` at 2:7,
`YEV3014` at 3:8 for `int64_below_minimum`, and the `YEV3015` message for
`float16_negative_upper_bound` are the ones the file states, and `var_reassignment`
prints `11` and `const_binding` prints `4`.

## Defect

1. **The `YEV3015` message for `UInt128` states `Int128`'s highest value.**
   `compiler/src/lexer.rs:625` gives `UInt128` the maximum `i128::MAX`, so the range
   the checker formats at `compiler/src/resolver.rs:488-499` prints
   "`UInt128`, which holds 0 to 170141183460469231731687303715884105727", and
   `tests/conformance/cases/uint128_lower_bound.err:4` pins that text. `UInt128` holds
   up to 340282366920938463463374607431768211455, which
   `docs/spec/06-lexical-structure.md:77` states and the `UInt128` row at `:94` relies
   on, and the `UInt64` message in the same list states `UInt64`'s true range (0 to
   18446744073709551615) even though this compiler cannot hold a value there either.
   So the case the new table names for `UInt128`'s lowest end carries a message that
   contradicts the same row's highest cell and the section the table sits in.

## What I did not check

- The Arabic source drafts under `docs/spec/source/` line by line; part 06 was checked
  against the code, which is what the phase is judged on.
- The raw text of the CI job log; the API gives the run's and each step's conclusion,
  all `success`.
- The claim that every command in the evidence was run before the push; that is a
  claim about the builder's process, not about the repository.

## Verdict

The round-ten failure is fixed the right way: part 06 §6.1 keeps one table, it covers
all fourteen types and both ends, every claim in it holds against the case files and
against the binary, and `compiler/tests/bound_table.rs` fails on a wrong code, a
missing case, a missing expectation, a wrong value and a missing row. The new
`int64_below_minimum` case exists, expects `YEV3014` at 3:8, and gives `Int64` a case
at each end. The suite, the map, the diagnostics document, the reserved-word list and
the version test all pass on my own run, with nothing stubbed and the declared gaps
honest.

What is left is a statement a reader is asked to believe and cannot: the one message
the new table's `UInt128` lowest cell points at says the type holds up to
170141183460469231731687303715884105727, and the row's other cell, and the table
above it, say 340282366920938463463374607431768211455. That is one range in
`compiler/src/lexer.rs` and one line in an expectation file to fix, and no behaviour
changes with it.

FAIL
