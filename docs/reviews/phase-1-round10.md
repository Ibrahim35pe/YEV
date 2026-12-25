# Phase 1, round 10: the code is right and one list of cases is still stale

Reviewed commit: `0df62bd`, "Phase 1 resubmission 9: the unsigned lower bounds, the
two verdict files, a table-only evidence file". This review answers
[`phase-1-round9.md`](phase-1-round9.md). The reviews before it are in this directory
as `phase-1.md` and `phase-1-round2.md` through `phase-1-round9.md`, and all of them
are in the repository at this commit, including `phase-1-round7.md`, which round nine
found missing.

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, table cell and console
excerpt below comes from running the commands on a fresh clone of `0df62bd`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD
0df62bd4b6d727e37487ffba2b09d5e16608a14b
$ rustc --version && cargo --version
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
$ cargo fmt --all -- --check                  # exit 0, no output
$ cargo clippy --all-targets -- -D warnings    # exit 0, "Finished `dev` profile"
$ cargo test                                   # 127 passed, 0 failed
$ ls tests/conformance/cases | wc -l           # 164
$ bash tools/run-examples.sh                   # 6 examples passed
$ bash tools/check.sh                          # "All checks passed."
```

`cargo test` breaks down as 100 unit tests, 10 CLI tests, 2 conformance tests, 3 map
tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word tests and 1
doctest. The case directory holds 164 files: 81 `.yev` programs, one `.notutf8`
program and 82 expectations (59 `.err`, 23 `.out`), so the evidence's "82 programs
and 82 expectation files" is exact, and the suite itself refuses an unbalanced
directory.

The CI run named in the submission,
<https://github.com/Ibrahim35pe/YEV/actions/runs/51701757661>, is on `0df62bd` and
concludes `success`; the API reports every step as `success`, including `Run the
conformance suite` and `Run the examples against their expected output`.

## The three round-nine defects

**1. The missing verdict is in the repository.** `phase-1-round7.md` was added by
`0df62bd` (`git log --format=%h --name-status -1` lists `A
docs/reviews/phase-1-round7.md`), and `docs/reviews/` now holds `phase-1.md` and
rounds two to nine. The evidence file no longer lists review files it does not have:
it names one review, `phase-1-round9.md`, at `docs/reviews/phase-1-evidence.md:3`.
Closed.

**2. The call-site count is gone.** `grep -rn "call site" --include='*.md'
--include='*.rs' .` finds the phrase only in the round-nine review itself, never in
the evidence file, which is now a table with no sentence about how many call sites
`outside_the_64_bit_range` has. Closed by removal.

**3. Part 06's claim about the ends is rewritten, and a second list in the same
section is still stale.** The sentence round nine quoted is gone from
`docs/spec/06-lexical-structure.md:43-51`, and what replaces it names cases that
exist. But `:89-97`, in the same section, still enumerates the cases that pin the
bounds and stops at `uint32_upper_bound` for the narrower types; it names none of the
five cases this commit adds. That is defect 1 below.

## The five new cases, run

Each program was run through `./target/debug/yev run`, and each `.err` file says what
the binary printed:

| Program | Printed | `.err` says |
| --- | --- | --- |
| `uint8_lower_bound` | `YEV3015`, "the value `-1` does not fit in `UInt8`, which holds 0 to 255", at 1:8 | code `YEV3015`, line 1, column 8 |
| `uint16_lower_bound` | `YEV3015`, "`-1` does not fit in `UInt16`, which holds 0 to 65535", at 1:8 | code `YEV3015`, line 1, column 8 |
| `uint32_lower_bound` | `YEV3015`, "`-1` does not fit in `UInt32`, which holds 0 to 4294967295", at 1:8 | code `YEV3015`, line 1, column 8 |
| `uint64_lower_bound` | `YEV3015`, "`-1` does not fit in `UInt64`, which holds 0 to 18446744073709551615", at 1:8 | code `YEV3015`, line 1, column 8 |
| `uint128_lower_bound` | `YEV3015`, "`-1` does not fit in `UInt128`, which holds 0 to 170141183460469231731687303715884105727", at 1:8 | code `YEV3015`, line 1, column 8 |

The harness compares the code, the line, the column and the message, and fails on a
case with no expectation or an expectation with no case
(`compiler/tests/conformance.rs:187`, `:193`; `cargo test --test conformance
every_expectation_belongs_to_a_case` is `1 passed`). All five cases run inside
`cargo test`, and the map at `docs/spec/conformance/README.md:37` and the evidence at
`docs/reviews/phase-1-evidence.md:22` both name all five.

## The evidence file

It is a table of requirement, command and result. It keeps no summary sentence: the
words "every", "both" and "nothing else" do not appear, "all" appears only inside
`cargo fmt --all` and `cargo clippy --all-targets`, and it counts no reviews. Its
counts are the ones I measured: 82 programs and 82 expectations (`:7`), and
`127 passed` (`:32`).

Every row I could run was run: `YEV3010` at 3:1 (`let_reassignment`), `YEV3011` at
3:5 (`parameter_is_bound_once`), `YEV3012` at 2:1 (`const_reassignment`), `YEV3013`
at 2:7 (`const_not_a_literal`), `YEV3014` for `integer_too_large`,
`int128_below_int64`, `int128_maximum` and `uint128_above_int64`, `YEV1021` for
`int128_minimum` and `uint128_maximum`, `YEV1010` at 2:5 for `reserved_word_as_name`,
the four version lines, and the `- name: Run the conformance suite` step at
`.github/workflows/ci.yml:38`. Q-12 and Q-05 are recorded where the evidence says.

## The suite has teeth, and nothing is stubbed

`grep -rn -E 'todo!|unimplemented!|#\[ignore\]|allow\(dead_code\)|allow\(unused'
compiler/ tests/` finds nothing. The conformance runner calls `yev::run` on every
case and compares the diagnostic field by field; the examples are ordinary programs
(`primes` prints the 15 primes below 50, `temperature` truncates `-7 / 2` to `-3`).
The declared gaps are honest: `print("a {x} b")` prints `a {x} b`, a computed `const`
is refused with `YEV3013`, and no normalization or confusable warning exists. The
bound table is one table with both bounds read (`compiler/src/lexer.rs:588-629`), and
the binary agrees with it in both directions: `print(128#Int8)` and `print(-129#Int8)`
are refused, `print(-128#Int8)` and `print(-9223372036854775808#Int64)` run, and
`print(1e309#Float64)` and `print(1e309#Decimal)` are refused earlier as `YEV1003`.

## Defects

1. **Part 06's second list of pinning cases does not name the cases this commit
   adds.** `docs/spec/06-lexical-structure.md:89-97`: "The cases that pin this are
   `literal_suffixes` and `negative_bounds` ... `int8_upper_bound`, `int8_lower_bound`,
   `int16_upper_bound`, `int16_lower_bound`, `int32_upper_bound`, `int32_lower_bound`,
   `uint8_upper_bound`, `uint16_upper_bound` and `uint32_upper_bound` for the narrower
   types ...". The three unsigned lower bounds are missing from the narrower-types
   group, and `uint64_lower_bound` and `uint128_lower_bound` are missing from the
   list entirely, although all five exist in `tests/conformance/cases/`, are named at
   `:43-51` and `docs/spec/conformance/README.md:37`, and are the subject of this
   resubmission. A reader who looks up the case that pins `UInt8`'s lower end in this
   paragraph finds none, and the two lists in the same section disagree about which
   cases pin the narrower types.

2. **The wider-integers group leaves `Int64`'s ends unnamed.**
   `docs/spec/06-lexical-structure.md:43-51` names `uint64_lower_bound`,
   `uint128_lower_bound`, `wide_integer_suffix`, `int128_maximum`,
   `int128_below_int64`, `int128_minimum`, `uint128_above_int64` and
   `uint128_maximum` "for the wider integers". `Int64`'s ends are pinned by
   `integer_bounds` (`9223372036854775807` and `-9223372036854775808` both run) and
   `int64_minimum` (`-9223372036854775808#Int64` runs), and none of the three is in
   the list, so the sentence that replaces "both ends of every type are therefore
   guarded, and each has a case" still leaves one of the wider types without a named
   case at either end.

## What I did not check

- The Arabic source drafts under `docs/spec/source/` line by line; part 06 was checked
  against the code, which is what the phase is judged on.
- The raw text of the CI job log; the API gives the run's and each step's conclusion,
  all `success`.
- The claim that every command in the evidence was run before the push; that is a
  claim about the builder's process, not about the repository.

## Verdict

The code is where round nine left it: the five unsigned lower bounds exist and report
`YEV3015` at 1:8 exactly as their expectations say, the two verdict files round nine
found missing are in the repository, the evidence is a table with no summary sentence
and exact counts, the `YEV3014` call-site sentence is gone, part 06's over-claim about
both ends of every type is gone, and the suite, the map, the diagnostics document, the
reserved-word list and the version test all pass on my own run with nothing stubbed
and the declared gaps honest.

What is left is the same failure one paragraph further down: part 06 §6.1 now holds
two lists of the cases that pin the bounds, and both of them leave out cases that
exist in the repository, one of them the five cases this commit added. Each is one
line to fix and none is a behaviour change; they are still statements a reader is
asked to believe, which is what this phase is accepted against.

FAIL
