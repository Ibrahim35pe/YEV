# Phase 1, round 4: the six defects, checked against the code

Reviewed commit: `fd6cb85`, "Phase 1 resubmission 3: the six round-three defects fixed".
The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), the third
[`phase-1-round3.md`](phase-1-round3.md), and the builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number and every console excerpt
below comes from running the commands on a clean clone of `fd6cb85`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git checkout fd6cb85
$ cargo fmt --all -- --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build --all-targets
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable with `rustfmt` and `clippy`. The crate has no dependencies, so the
build needs no network. Every experiment that breaks a test was made by editing one
file in this clone and then restoring it; `git status --porcelain` shows nothing but
this review file at the end, so the tree this review describes is the commit.

## The suite, as I ran it

- `cargo fmt --all -- --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0. `cargo build --all-targets` builds.
- `cargo test` reports 100 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **127 tests, all passing**. That is the count the evidence
  states at `docs/reviews/phase-1-evidence.md:27-28`.
- `tests/conformance/cases/` holds **118 files: 59 programs (58 `.yev` and one
  `.notutf8`) and 59 expectations (37 `.err` and 22 `.out`)**. The runner in
  `compiler/tests/conformance.rs` compiles and runs each program and compares either
  the exact standard output or the diagnostic's code, line, column and message. Nothing
  in the suite is skipped, and a case with no expectation fails the suite.
- `bash tools/run-examples.sh` prints `6 examples passed.`
- GitHub Actions run 51692445755 is `Success` on `fd6cb85`, total duration 29 s, with
  one annotation (the Node 20 deprecation notice for `actions/checkout@v4`).
- **57 codes** are raised in the five source files the document test reads, and **60**
  are documented: the 57 plus the retired `YEV1004`, `YEV1007` and `YEV1020`.
- **Four messages carry more than one code**, and the document's table has exactly
  those four rows.
- Nothing in `compiler/src` or `compiler/tests` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no `#[ignore]`, no `FIXME`. No code path in
  `compiler/src` keys on an example's name or on an expected output; the only match
  for any of the six example names is a string-concatenation unit test in
  `compiler/src/interp.rs:534-535`.

The suite is not decorative. I tampered with one file of each kind and each turned it
red, then restored the file:

- appending a line to `tests/conformance/cases/print_text.out`:
  `the_conformance_suite_passes` fails with "print_text: output differs".
- changing the code in `tests/conformance/cases/let_reassignment.err` from `YEV3010` to
  `YEV3011`: "let_reassignment: code YEV3010 (expected YEV3011)".
- writing a different line into `examples/expected/hello.out`:
  `every_example_matches_its_expected_output` fails.

## The six defects, one by one

1. **The pairs table and its test: fixed.** `docs/diagnostics.md:144-149` is now a
   three-column table whose Codes column holds every code of one message, and row
   `docs/diagnostics.md:146` lists `YEV3005`, `YEV4006` and `YEV4007` as one group.
   `compiler/tests/diagnostics_doc.rs:229-255` reads `cells[2]`, the Codes column only,
   and `compiler/tests/diagnostics_doc.rs:257-307` requires each listed group to be
   exactly one message's set of codes (`:280-291`) and every message with more than one
   code to be exactly one listed group (`:293-306`). The `all`-over-the-whole-table
   branch and the "each code appears somewhere" fallback that round three named are
   both gone.

   My own enumeration of the five source files, written separately from the test,
   agrees with the table: the multi-code messages are
   `undefined variable \`{}\`` = {`YEV3005`, `YEV4006`, `YEV4007`},
   `could not write program output: {}` = {`YEV4002`, `YEV4003`},
   `expected {}, found {}` = {`YEV2005`, `YEV2006`},
   `unknown function \`{}\`` = {`YEV3009`, `YEV4004`}, and no code carries two
   messages.

   The experiments round three asked for, and three more:

   | Change to `docs/diagnostics.md` | Result |
   | --- | --- |
   | delete `YEV4007` from row 146's Codes cell | fails: "the table lists the codes {"YEV3005", "YEV4006"}, which do not report one message" |
   | replace row 146's group with a second copy of `YEV4002`, `YEV4003` | fails at `:302`, naming ``undefined variable `{}` `` as reported by {`YEV3005`, `YEV4006`, `YEV4007`} |
   | delete `YEV4003` from the `YEV4002`/`YEV4003` row | fails (the table drops to three groups, which the guard at `:260-264` catches) |
   | delete row 146 entirely | fails (same guard) |
   | add a row `YEV1001`, `YEV1002` | fails: "the table lists the codes {"YEV1001", "YEV1002"}, which do not report one message" |
   | add `YEV1001` to row 146's Why cell only | passes, which is the point: only the Codes column is read |

2. **The `let` claim in part 06: fixed.** `docs/spec/06-lexical-structure.md:119-124`
   now says the compiler refuses an assignment to a `let` with `YEV3010`, allows one to
   a `var`, refuses one to a parameter with `YEV3011`, and names the three cases that
   pin it. No document still says the compiler lets a `let` be reassigned: a search of
   every Markdown file for "reassign", "still lets" and "bound once" finds only the
   rule itself and the three review files, which are historical records and are
   unchanged. `yev run` on `let x = 1; x = 2;` gives `YEV3010`, and on `var x = 1;
   x = 2;` prints `2`.

3. **Q-01: fixed.** `docs/spec/OPEN-QUESTIONS.md:15` marks Q-01 `CLOSED, 25 December
   2026` and `:26-31` says "Decided and implemented", names commit `4c098ff` and
   `YEV3010`/`YEV3011`, and lists `let_reassignment`, `var_reassignment` and
   `parameter_is_bound_once`. The old text is kept under "The original question, kept
   for the record", which is the shape the closed Q-12 uses too.

4. **Part 28: fixed.** `docs/spec/28-risks-and-open-decisions.md:56-60` names Q-05,
   Q-07 and Q-09 as the most important unsettled questions, and `:62-63` records Q-01
   as closed with the codes that enforce it.

5. **The pair count: fixed.** No count of pairs appears anywhere in
   `docs/reviews/phase-1-evidence.md`; the row at `:58` records that the sentence was
   removed. The other counts in the file are right: `:14` "59 programs", `:81` "118
   files: 59 programs and 59 expectations", `:27` "127 tests".

6. **The `Int128` limit: stated and pinned, but the sentence around it is false.** See
   defect 1 below. `docs/spec/06-lexical-structure.md:59-65` states the limit,
   `tests/conformance/cases/int128_minimum.yev:3` writes the literal, and
   `int128_minimum.err:1-4` pins `YEV1021` at 3:8. That part is done.

## Defects that remain

### 1. Part 06 says every other bound of every implemented type is writable, and `UInt64`'s maximum is not

`docs/spec/06-lexical-structure.md:59-63`:

> One bound is therefore not writable yet ... Every other bound of every implemented
> type is writable

There are at least two unwritable bounds, and the second one is pinned by a case that
has been in the suite since the first resubmission, `70d879c`.

`UInt64` is a type the compiler checks and whose range it states. `numeric_suffix` in
`compiler/src/lexer.rs:610` gives it `0` to `u64::MAX`, and the `YEV1015` message says
so: "which holds 0 to 18446744073709551615". Its maximum cannot be written:

```console
$ printf 'print(18446744073709551615#UInt64);' > w.yev
$ yev run w.yev
error[YEV3014]: the literal `18446744073709551615` does not fit in a 64-bit integer: write it with a minus sign, or use a wider type
```

`tests/conformance/cases/wide_integer_suffix.yev:1` is exactly that program and
`wide_integer_suffix.err:1-4` pins the refusal. The same holds above the 64-bit range
for the 128-bit type: `340282366920938463463374607431768211455#UInt128` gives `YEV1021`
("integer literals go up to 128 bits"), because `compiler/src/lexer.rs:611` gives
`UInt128` the magnitude `i128::MAX`.

The paragraph therefore contradicts the rule just above it, at
`docs/spec/06-lexical-structure.md:53-56`: "A value above 9223372036854775807 with no
minus sign in front of it is refused (`YEV3014`)". That rule is what refuses `UInt64`'s
maximum, so the claim that only one bound is unwritable cannot stand beside it.

`docs/reviews/phase-1-evidence.md:59` repeats the claim and says `integer_bounds` and
`int64_minimum` prove it. They do not: neither case writes a `UInt64` or a `UInt128`
bound.

The fix is a sentence: name both 128-bit limits (the lowest `Int128` and the highest
`UInt128`) and say that a `UInt64` value above 9223372036854775807 is refused by
`YEV3014`, or scope the claim to the types the compiler holds as values and drop
"every other bound".

## What I could not verify, and why

- **The inside of the CI job.** The public run page shows the result, duration and
  commit, not the per-step log. I ran every step locally and they pass, so the claim
  stands, but I did not read the CI log lines themselves.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged parts this round touches (06 §6.1, §6.3, §6.4; 28 §28.4; OPEN-QUESTIONS Q-01)
  against the code, not the drafts against the merges.

## Verdict

The harness is real and the counts are exact: 127 tests, 59 conformance programs, six
examples, green CI on the reviewed commit, no stubs, no invented output, and the
untouched compiler still behaves as the earlier rounds verified (reserved words,
`let`/`var`/`const`, multi-line text, exponent literals, the six examples).

Five of the six round-three defects are fixed outright and the test for the first is
now both strict and correctly aimed: it reads only the Codes column, it fails when a
code is deleted from a group, it fails when a group is unlisted, and it passes when a
stray code appears only in the prose beside the group.

The sixth is half fixed. The `Int128` limit is stated and pinned, but the sentence
that states it also claims every other bound of every implemented type is writable,
and `18446744073709551615#UInt64` is refused with `YEV3014` by the case
`wide_integer_suffix` that the suite already runs. A specification part that says a
bound is writable when the compiler refuses it is the same defect round three found,
moved from `Int128` to `UInt64`.

FAIL
