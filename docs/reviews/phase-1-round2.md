# Phase 1, round 2: the ten defects, checked against the code

Reviewed commit: `70d879c`, "Phase 1 resubmission: the ten review defects fixed".
The first-round review is [`phase-1.md`](phase-1.md) and the builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number and every console excerpt
below comes from running the commands on a clean clone of `70d879c`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git checkout 70d879c
$ cargo fmt --all -- --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable with `rustfmt` and `clippy`. The crate has no dependencies, so
the build needs no network. The scratch experiments that follow were run in a second
clone of the same commit, so the working tree here is untouched.

## The suite, as I ran it

- `cargo fmt --all -- --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0.
- `cargo test` reports 98 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 5 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **124 tests, all passing**. That is exactly the count the
  evidence states.
- `tests/conformance/cases/` holds **104 files: 52 programs (51 `.yev` and one
  `.notutf8`) and 52 expectations**, all passing. `tests/conformance.rs` really
  compiles and runs each program and compares either the exact standard output or the
  diagnostic's code, line, column and message.
- `bash tools/run-examples.sh` prints `6 examples passed`.
- GitHub Actions run 51688899369 is `completed / success` on `70d879c`
  (started 2026-12-24T23:47:56Z, finished 23:48:20Z). The conformance suite is its
  own step at `.github/workflows/ci.yml:38`.
- Nothing in `compiler/src` or `compiler/tests` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no hard-coded expected output. The `.out` files are
  what the compiler really prints, because the conformance runner produces them by
  running the programs.

## The ten defects, one by one

1. **Float suffix range check. Fixed.** `70000.0#Float16` is rejected with `YEV1015`
   ("which holds -65504 to 65504"), `65504.0#Float16` is accepted, `65505.0#Float16`
   is rejected, and a 41-digit `1` followed by forty `0`s with `.0#Float32` is
   rejected with `YEV1015`. The check is at `compiler/src/lexer.rs:675-708`.
2. **`-128#Int8`. Fixed for `Int8`, `Int16` and `Int32`, not for `Int64`.** `-128#Int8`
   prints `-128`, `-32768#Int16` and `-2147483648#Int32` print their values, and
   `-129#Int8` is rejected. `-9223372036854775808#Int64` is still rejected: see
   defect 3 below.
3. **`Byte` is no longer a numeric suffix. Fixed, with a stale example left behind.**
   `1#Byte` and `0b1010#Byte` both give `YEV1016`, and `docs/grammar.md:37-41` now
   excludes `Byte`, `Bytes` and `Buffer`. Part 06 §6.1 line 35 still uses
   `0b1010#Byte` as an example: see defect 1 below.
4. **Part 06 §6.4 no longer understates the compiler. Fixed for the row the review
   named.** The float row now states suffixes and the finite requirement, and rows
   for literal suffixes and `const` were added. The keywords row has a new omission:
   see defect 5 below.
5. **Every part-06 rule has a real positive and a real negative check. Fixed.** The
   map in `docs/spec/conformance/README.md` has no `none` anywhere. In a scratch copy
   I deleted the `YEV-LEX-10` row and `cargo test --test conformance_map` failed with
   `rules with no map row: ["YEV-LEX-10"]`. I then put a passing case
   (`text_keeps_whitespace`) on the negative side of `YEV-LEX-04` and the test failed
   with ``YEV-LEX-04: `text_keeps_whitespace` is on the negative side but it is a
   program that must run``. Both breaks are caught.
6. **The diagnostics test can now see one code with two messages in one file.
   Fixed.** In a scratch copy I added a second `Diagnostic::new(Phase::Lex,
   "YEV1003", "a completely different condition", ...)` to `compiler/src/lexer.rs`.
   `cargo test --test diagnostics_doc` failed: `YEV1003: "a completely different
   condition" and "`{}` is not a number this compiler can represent" both in
   lexer.rs`. The detector's own test (`two_conditions_under_one_code_are_noticed`)
   covers it.
7. **A float too large for 64 bits is rejected. Fixed.** A 400-digit literal with
   `.0` gives `YEV1003` with the long value abbreviated, and exit code 1. The
   documented condition is now reachable.
8. **The map's negative side and the side test. Fixed.** `YEV-LEX-04`'s negative
   check is now `missing_separator` (a `.err` case), and the test rejects a passing
   case on a negative side, as defect 5's experiment shows.
9. **`UInt64`/`UInt128` caps documented where the spec states ranges. Fixed.**
   `YEV1020` and `YEV1021` exist, are documented in `docs/diagnostics.md:66-67`, and
   are stated in part 06 §6.1 lines 47-50 and §6.4. `18446744073709551615#UInt64`
   gives `YEV1020` and `340282366920938463463374607431768211455#UInt128` gives
   `YEV1021`.
10. **Part 26 §26.2. Declared, and the claim is honest.** `yev --version` prints
    `channel nightly` as a fourth line, `docs/VERSION.md:20` states what each of the
    four channels promises and that this build is `nightly`, and `ROADMAP.md:70-72`
    says the channels as a release process are Phase 13's work. That meets "implement
    it or remove it from the claims".

Seven of the ten are fixed outright. Defect 2 is fixed for three of the four signed
types it was about and remains broken for `Int64`.

## Defects that remain

### 1. Part 06 §6.1 uses `0b1010#Byte` as a valid suffix example, in the paragraph that forbids it

`docs/spec/06-lexical-structure.md:34-39` reads: "A literal fixes its type with `#`
and the type's name: `255#UInt8`, `1.5#Float32`, `0b1010#Byte`. ... `Byte`, `Bytes`
and `Buffer` are not numeric types there: they are raw data, so a number cannot take
their type by a suffix (`YEV1016`)."

The third example is the thing the next sentence forbids, and the compiler rejects it:

```console
$ printf 'print(0b1010#Byte);\n' > t.yev && yev run t.yev
error[YEV1016]: `Byte` is not a numeric type name: a literal suffix must name Int8 to Int128, UInt8 to UInt128, Int, UInt, Float16, Float32, Float64 or Decimal
```

`docs/grammar.md:37-41` was corrected and this sentence was not. The defect 3 fix is
incomplete.

### 2. Part 06 §6.1's second range example, `1e39#Float32`, is not a YEV literal at all, and the evidence says it produces `YEV1015`

`docs/spec/06-lexical-structure.md:44-46`: "For a number with a fractional part the
check is on the absolute value against the type's range: `70000.0#Float16` is rejected
because binary16 holds up to 65504, and `1e39#Float32` because binary32 holds about
3.4e38."

YEV has no exponent form: `docs/grammar.md:34` is
`float-literal = digit { [ sep ] digit } "." digit { [ sep ] digit }`. The lexer
agrees, and the rejection comes from the wrong place:

```console
$ printf 'print(1e39#Float32);\n' > t.yev && yev run t.yev
error[YEV1008]: unexpected character `#`
  --> t.yev:1:11
```

`1e39` lexes as the integer `1` and the identifier `e39`, so `#` is an unexpected
character. The same holds for `1.0e39`, which fails at the parser with `YEV2005`.

The evidence repeats the false claim: `docs/reviews/phase-1-evidence.md:40` says
"`70000.0#Float16` and `1e39#Float32` are rejected with `YEV1015`", and the commit
message says the same. No conformance case covers it; `float_suffix_does_not_fit`
uses `70000.0#Float16` only. Either the example becomes a literal the grammar has (a
41-digit `1...0.0#Float32` does produce `YEV1015`, and I ran it), or the sentence and
the evidence go.

### 3. The lowest `Int64` still cannot be written with a suffix, so defect 2 is only three quarters fixed

`compiler/src/lexer.rs:644-646` explains the rule: "a signed type has to accept the
magnitude of its lowest value, or `-128#Int8` could never be written." The magnitude
check at line 647 passes for `9223372036854775808` with `#Int64`, and then line 659
rejects it for being above `i64::MAX`:

```console
$ printf 'print(-9223372036854775808#Int64);\n' > t.yev && yev run t.yev
error[YEV1020]: the value `9223372036854775808` fits `Int64`, but this compiler holds integer literals in 64 bits: values above 9223372036854775807 arrive with the 128-bit types
```

`-9223372036854775808` is `Int64`'s lowest value and needs no 128-bit type, and the
diagnostic's own message says the value "fits `Int64`". The conformance suite avoids
the case: `integer_bounds` writes `-9223372036854775807 - 1`. Part 06 §6.1 lines
40-43 say the lowest value of a signed type is writable, and for `Int64` it is not.
`Int128`'s lowest value has the same shape (`magnitude` is `i128::MAX`,
`compiler/src/lexer.rs:569`), though there the 128-bit gap of §6.4 covers it.

### 4. A range diagnostic for a base-prefixed literal reports the digits as if they were decimal, and contradicts itself

`compiler/src/lexer.rs:651-655` formats `YEV1015` with `abbreviate(digits)`, which is
the digit string in its own base with no prefix and no conversion:

```console
$ printf 'print(0x100#UInt8);\n' > t.yev && yev run t.yev
error[YEV1015]: the value `100` does not fit in `UInt8`, which holds 0 to 255
```

The value is 256, and the message says a value of 100 does not fit a range that
starts at 0 and ends at 255. The same formatting is used by `YEV1020`
(`compiler/src/lexer.rs:662-665`), where `0xFFFFFFFFFFFFFFFF#UInt64` reports the value
as `FFFFFFFFFFFFFFFF`. The rejection is right and the message is wrong, which is the
one thing a diagnostic may not be. No conformance case covers a base-prefixed literal
out of range: `suffix_does_not_fit` uses the decimal `300#UInt8`.

### 5. Part 06 §6.4's keywords row omits `const`, an implemented keyword

`docs/spec/06-lexical-structure.md:121`: "`let`, `var`, `fn`, `return`, `if`, `else`,
`while`, `true`, `false`; every other §6.2 word is reserved and rejected as a name
(`YEV1010`)". `const` is an implemented keyword (`compiler/src/token.rs:95`), it has
its own diagnostics (`YEV3012`, `YEV3013`), it has a conformance case
(`const_binding`) and it appears in §6.3's own example. `docs/grammar.md:54` was
updated to list it; this row was not. The row now understates the compiler in the
table this phase exists to keep exact, which is the defect 4 class.

### 6. Three documents say a test pins the exact `--version` output, and no test does

`compiler/tests/cli.rs:117-126` checks that `--version` succeeds, that the output has
four lines, and that each line contains `language `, `compiler `, `edition ` or
`channel `. It never asserts a version value:

```rust
assert!(text.contains("language "), "stdout: {text}");
...
assert_eq!(text.lines().count(), 4, "stdout: {text}");
```

A change from `language 0.1` to `language 99.9` passes. `docs/VERSION.md:44-46` ("A
test pins the exact output of `--version` ... so a change to any of the three
identities is a visible, deliberate change"), `docs/reviews/phase-1-evidence.md:20`
("a test pins the exact output") and `ROADMAP.md:111` ("a test asserts the exact
output") all claim more than the test does.

### 7. Minor: `docs/diagnostics.md` rule 3 is contradicted by the compiler's own table

`docs/diagnostics.md:31-33`: "**One condition, one code.** Two code paths that report
the same condition share a code." Three pairs break it and the test cannot see them,
because it checks one code for two messages and not one message for two codes:

- `YEV4006` and `YEV4007`, both `undefined variable \`{name}\``
  (`compiler/src/interp.rs:271-291`).
- `YEV4002` and `YEV4003`, both `could not write program output: {error}`
  (`compiler/src/interp.rs:65-69` and `:224-228`).
- `YEV3006` and `YEV3007`, the same arity condition with two spellings
  (`compiler/src/resolver.rs:292-311`).

These are Phase 0 codes, but the rule and the table are this phase's, and the phase's
evidence row calls diagnostics "data: every code is documented, no code is stale, and
one code never carries two conditions". The rule as written is not true of the
compiler it documents.

## What I could not verify, and why

- **The inside of the CI job.** The public run page shows the run's result and
  duration, not the per-step log. I reproduced every step locally instead and they
  pass, so the claim stands, but I did not read the CI log lines themselves.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged parts this phase touches (06 in full, 07 §7.1, 23 §23.1, 26 §26.2) against
  the code, not the drafts against the merges.

## Verdict

The harness is real and the counts are exact: 124 tests, 52 conformance cases, six
examples, green CI on the reviewed commit, no stubs and no invented output. Seven of
the ten first-round defects are fixed outright, and two of the three tests the last
review found toothless now fail when broken, which I confirmed by breaking them.

Defect 2 is fixed for `Int8`, `Int16` and `Int32` and still broken for `Int64`, so the
lowest `Int64` cannot be written with a suffix while the diagnostic tells the
programmer the value fits. The normative paragraph that was corrected for `Byte` still
uses `0b1010#Byte` as its example two sentences before forbidding it, and its second
range example, `1e39#Float32`, is not a literal the language has, so the evidence and
the commit message both claim a `YEV1015` that is really a `YEV1008`. A range
diagnostic for a base-prefixed literal reports a value that fits while rejecting it.
Part 06 §6.4, rewritten in this commit to stop understating the compiler, now omits
`const` from the keywords it says are implemented. And three documents claim a test
pins the exact version output when it pins only the number of lines.

Under the author's rule for every phase, complete, with no errors and no simulation,
and reviewed before the next one, this phase is not done yet.

FAIL
