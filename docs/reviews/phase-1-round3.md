# Phase 1, round 3: the seven defects, checked against the code

Reviewed commit: `0ed9f57`, "Phase 1 resubmission 2: the seven round-two defects fixed".
The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), and the builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number and every console excerpt
below comes from running the commands on a clean clone of `0ed9f57`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git checkout 0ed9f57
$ cargo fmt --all -- --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build --all-targets
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable with `rustfmt` and `clippy`. The crate has no dependencies, so
the build needs no network. Every experiment that breaks a test was run in a second
clone of the same commit, so the working tree here is untouched.

## The suite, as I ran it

- `cargo fmt --all -- --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0. `cargo build --all-targets` builds.
- `cargo test` reports 100 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **127 tests, all passing**. That is the count the evidence
  states at `docs/reviews/phase-1-evidence.md:27-28`.
- `tests/conformance/cases/` holds **116 files: 58 programs (57 `.yev` and one
  `.notutf8`) and 58 expectations (36 `.err` and 22 `.out`)**. The runner in
  `compiler/tests/conformance.rs` compiles and runs each program and compares either
  the exact standard output or the diagnostic's code, line, column and message; the
  `.notutf8` case goes through the reader. Nothing in the suite is skipped.
- `bash tools/run-examples.sh` prints `6 examples passed.`
- GitHub Actions run 51690398902 is `completed / success` on
  `0ed9f572fc76b5a60626b9f71151d3f5d624dedd` (created 2026-12-25T00:00:08Z, finished
  00:00:36Z). The conformance suite is its own step at `.github/workflows/ci.yml:38`.
- Nothing in `compiler/src` or `compiler/tests` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no `#[ignore]`, and the expected outputs are produced
  by running the programs, not by copying what the compiler prints.

## The seven defects, one by one

1. **`0b1010#Byte` — fixed.** `docs/spec/06-lexical-structure.md:34-39` now reads
   `255#UInt8`, `1.5#Float32`, `0b1010#UInt8`, and `print(0b1010#Byte)` gives
   `YEV1016`. `byte_is_not_numeric` pins `1#Byte` with the same code.
2. **The exponent claims — fixed, and the form was implemented rather than dropped.**
   The lexer reads an exponent at `compiler/src/lexer.rs:93-215`. `1e3` prints 1000,
   `1E3` prints 1000, `1.5e2` prints 150, `2e-2` prints 0.02 (`exponent_forms`,
   which also covers `1_0e1`); `1e` and `1e+` give `YEV1023` (`bad_exponent`);
   `1e3#Int8` and `1e3#Int64` give `YEV1022`; `1e39#Float32` gives `YEV1015` with
   "which holds -3.4028235e38 to 3.4028235e38" and `1e39#Float16` gives `YEV1015`
   with "-65504 to 65504" (`exponent_does_not_fit` uses the `Float16` one);
   `1e400` gives `YEV1003`. `0x1e3` is still the hexadecimal 483, and `1e3e3` and
   `1e3.5` are rejected. Part 06 §6.1 lines 44-50 and `docs/grammar.md:34-35` state
   the form, so the paragraph, the evidence and the commit message are now true.
3. **The lowest `Int64` — fixed.** `compiler/src/lexer.rs:606` gives `Int64` the
   magnitude `1 << 63`, so `-9223372036854775808` and `-9223372036854775808#Int64`
   both print `-9223372036854775808` (`int64_minimum`), and
   `-9223372036854775808#Int` does too. `integer_bounds` writes both bounds directly
   instead of `-9223372036854775807 - 1`, and `9223372036854775808` is `YEV3014`.
4. **The base-prefixed range message — fixed.** `compiler/src/lexer.rs:275` builds
   the shown literal from the prefix and the digits, so `print(0x100#UInt8)` says
   "the value `0x100` does not fit in `UInt8`, which holds 0 to 255".
   `based_literal_suffix_does_not_fit` pins it.
5. **The §6.4 keyword row — fixed.** `docs/spec/06-lexical-structure.md:128` lists
   `let`, `var`, `const`, `fn`, `return`, `if`, `else`, `while`, `true`, `false`.
6. **The exact `--version` test — fixed.** `compiler/tests/cli.rs:117-127` compares
   the whole of stdout with the four exact lines. Changing `LANGUAGE_VERSION` from
   `"0.1"` to `"0.2"` makes it fail with the two strings printed side by side, so a
   change to any identity is visible. The three documents that claimed this
   (`docs/VERSION.md:44-46`, `docs/reviews/phase-1-evidence.md:16`,
   `ROADMAP.md:111`) are now true.
7. **The diagnostics rule and the pairs — not fixed.** The rule is restated and six
   pairs are listed, but the table is missing a pair the compiler really has, and the
   new test cannot see it. See defect 1 below. The retired codes are correct:
   `YEV1004` and `YEV1020` are marked retired at `docs/diagnostics.md:79-84`, and
   removing the words "is retired" from the `YEV1020` entry makes
   `every_documented_code_still_exists` fail, which I ran.

Six of the seven are fixed outright.

## Defects that remain

### 1. The code-pairs table omits `YEV4006`/`YEV4007`, and the test that is meant to catch an unlisted pair passes with it present

`compiler/src/interp.rs:285-288` raises `YEV4006` with
`format!("undefined variable `{name}`")`, and `compiler/src/interp.rs:300-303`
raises `YEV4007` with the same format string. Both are runtime codes, so this is one
message with two codes inside one phase, and the document itself records both
messages as identical at `docs/diagnostics.md:125-126`. The pairs table at
`docs/diagnostics.md:143-150` does not list that pair. It lists `YEV3005`/`YEV4006`
and `YEV3003`/`YEV4007`, which are the cross-phase pairs; the runtime/runtime
duplicate is the one round two named and the one still missing.

The new test does not catch it because of how it decides that a message is covered
(`compiler/tests/diagnostics_doc.rs:278-285`):

```rust
let covered = pairs
    .iter()
    .all(|(first, second)| codes.contains(first) && codes.contains(second))
    || codes.iter().all(|code| {
        pairs
            .iter()
            .any(|(first, second)| code == first || code == second)
    });
```

The first branch uses `all` over every row of the table, so it can only be true for a
message whose codes include both members of *every* listed pair; no real message does.
The second branch accepts any set of codes as long as each code appears somewhere in
the table, which is exactly the situation here: `YEV3005`, `YEV4006` and `YEV4007`
all appear in the table, so the extra code is invisible.

I deleted the second branch in a scratch clone and ran the test: it fails today, and
the failure lists `"undefined variable `{}`" is reported by {"YEV3005", "YEV4006",
"YEV4007"}` among the unlisted sets. So the pair is there, and only the fallback hides
it. The first branch also needs `any` (or set equality with one listed pair) rather
than `all`, since as written it can never be satisfied. The rule's last sentence,
"a condition that only one phase can see never gets a second code"
(`docs/diagnostics.md:39`), is false for this pair: both codes are runtime.

### 2. Part 06 §6.3 still says the bootstrap compiler lets a `let` be reassigned

`docs/spec/06-lexical-structure.md:111-114`: "Note the difference from the bootstrap
compiler, which lets a `let` binding be reassigned. The specification's meaning of
`let` and `var` governs; the compiler gap is recorded in OPEN-QUESTIONS.md, Q-01, and
closed by a phase in ROADMAP.md."

The compiler does not let a `let` be reassigned. `let x = 1; x = 2;` gives
`YEV3010` ("it was declared with `let`, which binds a name once; declare it with
`var`"), `let_reassignment` pins it, and §6.4 of the same part says "`let` is
immutable (`YEV3010`)" at line 134. The note contradicts the table below it and the
compiler it describes, in the part whose stated purpose is that "a specification that
does not say what exists invites false claims about what works" (line 119-120).
`YEV3010` has been implemented since commit `4c098ff` ("Lexical freeze: let/var,
reserved words, base literals").

### 3. `OPEN-QUESTIONS.md` Q-01 says the decision is "not yet implemented"

`docs/spec/OPEN-QUESTIONS.md:26-29`: "State of the work. Decided; not yet
implemented. ... its enforcement with the type system (Phase 2). Until then the
compiler still lets a `let` be reassigned, which is a known, recorded gap rather than
an open question."

The enforcement is in Phase 1 and is in the compiler (`YEV3010`, `YEV3011`,
`YEV3012`), and the examples are already migrated to `var` where they reassign. The
state of the work is the opposite of what the entry says, so the entry that exists to
record the gap records a gap that no longer exists.

### 4. Part 28 lists the closed Q-01 among the questions the specification has not settled

`docs/spec/28-risks-and-open-decisions.md:56-59` says the questions "that neither
document answers ... The most important are the meaning of `let` against the bootstrap
compiler (Q-01), ..." Q-01 is marked `CLOSED, 25 December 2026` at
`docs/spec/OPEN-QUESTIONS.md:15` and has a decision, so it is not an unsettled
question and not one of the most important ones.

### 5. The evidence says the pairs table has four rows and lists six

`docs/reviews/phase-1-evidence.md:41`: "the document now has a table of the four pairs
(`YEV3005`/`YEV4006`, `YEV3003`/`YEV4007`, `YEV4002`/`YEV4003`, `YEV3006`/`YEV3007`,
`YEV2005`/`YEV2006`, `YEV3009`/`YEV4004`)". The table at
`docs/diagnostics.md:143-150` has six rows. And, as defect 1 shows, six is still not
the number of pairs the compiler has.

### 6. `Int128`'s lowest value cannot be written, and `YEV1021` says it is beyond 128 bits

`compiler/src/lexer.rs:606` gives `Int128` the magnitude `i128::MAX`, not `2^127`, so
`print(-170141183460469231731687303715884105728#Int128)` gives:

```console
error[YEV1021]: the value `170141183460469231731687303715884105728` is larger than this compiler can hold: integer literals go up to 128 bits
```

The value needs exactly 128 bits, which is the limit the message states, and part 06
§6.1 lines 40-43 say the whole-number check is on the magnitude precisely so that the
lowest value of a signed type is writable. For `Int128` it is not, and neither §6.1
nor §6.4 records this limit; §6.1 line 56 says `YEV1021` is for "a literal beyond 128
bits", which this literal is not. There is no conformance case for it. This is the
same shape as round two's defect 3, moved to the 128-bit boundary, and it is the one
boundary the "128-bit literal" fix did not cover.

## What I could not verify, and why

- **The inside of the CI job.** The public run page shows the run's result, duration
  and commit, not the per-step log. I reproduced every step locally and they pass, so
  the claim stands, but I did not read the CI log lines themselves.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged parts this phase touches (06 in full, 07 §7.1, 23 §23.1, 26 §26.2) against
  the code, not the drafts against the merges.

## Verdict

The harness is real and the counts are exact: 127 tests, 58 conformance programs, six
examples, green CI on the reviewed commit, no stubs, no invented output, and the
exponent form, the lowest `Int64`, the base-prefixed range message, the keyword row
and the exact `--version` test are all fixed and pinned.

The seventh defect is not fixed. The pairs table is missing `YEV4006`/`YEV4007`, the
two runtime codes that carry one message, and the test written for this defect cannot
see it: its first branch uses `all` over the whole table and can never hold, and its
fallback accepts any codes that each appear somewhere in the table. Deleting the
fallback makes the test fail on the current commit, which is the proof that the pair
is unlisted and the test is blind to it.

Two documents also still describe a compiler that no longer exists: part 06 §6.3 and
Q-01 both say a `let` can be reassigned, which the compiler has rejected with
`YEV3010` since the lexical freeze, and part 28 lists that closed question among the
unsettled ones. The evidence miscounts its own table, and the lowest `Int128` is
unwritable with a diagnostic that says it exceeds 128 bits.

Under the author's rule for every phase, complete, with no errors and no simulation,
and reviewed before the next one, this phase is not done yet.

FAIL
