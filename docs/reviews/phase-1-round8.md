# Phase 1, round 8: the dead bound one variant over, and the value the message still gets wrong

Reviewed commit: `264697f`, "Phase 1 resubmission 7: the dead bound removed, the
message behaviour stated". The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), the third
[`phase-1-round3.md`](phase-1-round3.md), the fourth
[`phase-1-round4.md`](phase-1-round4.md), the fifth
[`phase-1-round5.md`](phase-1-round5.md), and the sixth
[`phase-1-round6.md`](phase-1-round6.md). The builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, table cell and console
excerpt below comes from running the commands on a fresh clone of `264697f`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD
264697f4db00e102acf87cf72d93965f5f2b239d
$ rustc --version && cargo --version
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
$ cargo fmt --all -- --check                  # exit 0, no output
$ cargo clippy --all-targets -- -D warnings    # exit 0, "Finished `dev` profile"
$ cargo test                                   # 127 passed, 0 failed
$ ls tests/conformance/cases | wc -l           # 148
$ bash tools/run-examples.sh                   # 6 examples passed
```

`cargo test` breaks down as the evidence says: 100 unit tests, 10 CLI tests, 2
conformance tests, 3 map tests, 2 reserved-word tests, 6 diagnostics-document tests,
3 example tests and 1 doctest. The case directory holds 148 files, which the
conformance test itself refuses to leave unbalanced: 74 programs, 74 expectations.

The CI run named in the submission,
<https://github.com/Ibrahim35pe/YEV/actions/runs/51698682288>, is on `264697f` and
concludes `success`; every step, including `Run the conformance suite` and `Run the
examples against their expected output`, concludes `success`.

## The two round-seven defects

**1. The dead `Float` field is gone.** `NumericKind::Float` is now `Float { max: f64 }`
(`compiler/src/lexer.rs:600`), and the diagnostic builds its range from that single
value at `compiler/src/resolver.rs:480-481`. Nothing else in the crate holds a float
bound.

**2. `0x100#UInt8` reports 256.** Run on the clone:

```console
$ printf 'print(0x100#UInt8);' > w.yev && ./target/debug/yev run w.yev
error[YEV3015]: the value `256` does not fit in `UInt8`, which holds 0 to 255
```

`tests/conformance/cases/based_literal_suffix_does_not_fit.err:4` records the same
message, and `docs/reviews/phase-1-evidence.md:42` now says the message prints the
value the literal denotes. That defect is closed.

## The rest of the bound table, re-run

Every bound the evidence names was written into a program and run:

| Program | Result |
| --- | --- |
| `print(-9223372036854775808);` | prints `-9223372036854775808` |
| `print(9223372036854775807);` | prints `9223372036854775807` |
| `print(9223372036854775808);` | `YEV3014` |
| `print(18446744073709551615#UInt64);` | `YEV3014` |
| `print(170141183460469231731687303715884105727#Int128);` | `YEV3014` |
| `print(-170141183460469231731687303715884105728#Int128);` | `YEV1021` |
| `print(340282366920938463463374607431768211455#UInt128);` | `YEV1021` |
| `print(-128#Int8);` / `print(128#Int8);` | prints `-128` / `YEV3015` |
| `print(65504.0#Float16);` / `print(65505.0#Float16);` | prints `65504` / `YEV3015` |
| `print(3.4028234663852886e38#Float32);` | runs, prints the value |
| `print(3.4028235e38#Float32);` | `YEV3015` |

## The checks have teeth

The three checks the evidence invites a reviewer to break were broken, and each one
failed as claimed:

- moving `literal_suffixes` from the positive to the negative column of
  `docs/spec/conformance/README.md` made `conformance_map` fail with
  "`YEV-LEX-07`: `literal_suffixes` is on the negative side but it is a program that
  must run";
- deleting `YEV4007` from the code-pairs row in `docs/diagnostics.md` made
  `one_message_gets_one_code_except_the_listed_groups` fail;
- changing `LANGUAGE_VERSION` in `compiler/src/lib.rs` made
  `version_and_help_are_available` fail.

The tree was restored after each; `git status` is clean.

Nothing in `compiler/` is stubbed: no `todo!`, `unimplemented!`, `#[ignore]` or
hard-coded program output, the conformance harness runs `yev::run` on each case and
compares code, line, column and message, and the examples are ordinary programs whose
golden files match the binary (`primes` counts 15 primes below 50, `temperature`
truncates `-7 / 2` to `-3`). The gaps the evidence declares are honest: `print("a {x}
b")` prints the braces literally, no normalization or confusable warning exists, and a
`const` still needs a literal.

## Defects

1. **The dead field is not gone; it moved to the other variant.**
   `compiler/src/lexer.rs:589-596` still declares `magnitude: i128` on
   `NumericKind::Integer`, `:608` and `:614` thread it through, and `:625-634` fill it
   in. Nothing reads it: `grep -rn magnitude compiler/` returns only those definition
   and construction lines, and both readers destructure `Integer { min, max, .. }`
   (`compiler/src/resolver.rs:461`) or match `Integer { .. }`
   (`compiler/src/lexer.rs:671`). It is a second copy of a bound, exactly as the
   round-seven `Float` field was: `:630-633` repeat the `max` of `UInt8`, `UInt16`,
   `UInt32` and `UInt64` beside it, and `:629` and `:634` give `Int128` and `UInt128`
   `i128::MAX`, which is not the largest magnitude those types hold
   (`170141183460469231731687303715884105728` and
   `340282366920938463463374607431768211455`). The comment above the field, "the
   largest magnitude the type holds", is false for both. The commit message says the
   dead field was deleted "so there is no second copy of a bound to fall out of step";
   there is one.

2. **A negated float literal's message reports its magnitude, not its value.**
   `compiler/src/resolver.rs:294-317` handles `-` in front of an integer literal and
   falls through at `:316` for every other operand, so a negated float reaches
   `check_float_type` (`:473-486`) as a positive value and `does_not_fit` (`:487-497`)
   prints that positive value:

   ```console
   $ printf 'print(-65505.0#Float16);' > w.yev && ./target/debug/yev run w.yev
   error[YEV3015]: the value `65505` does not fit in `Float16`, which holds -6.5504e4 to 6.5504e4
   $ printf 'print(-1e39#Float16);' > w.yev && ./target/debug/yev run w.yev
   error[YEV3015]: the value `1000000000000000000000000000000000000000` does not fit in `Float16`, which holds -6.5504e4 to 6.5504e4
   ```

   The integer path does not do this: `print(-129#Int8);` reports "the value `-129`".
   `docs/reviews/phase-1-evidence.md:42` says the message prints "the value the literal
   denotes", which is not what these two lines print. No conformance case covers a
   negative float literal at all (`grep -rn Float tests/conformance/cases/*.yev` finds
   only `65505.0`, `70000.0`, `1e39`, `3.4028235e38` and the accepted values), so the
   suite cannot see it, and the claim at `phase-1-evidence.md:87` that "both ends of
   every numeric type now have a case" is not true of `Float16` or `Float32`.

3. **The evidence file is a review behind, and cites a verdict that is not in the
   repository.** `docs/reviews/phase-1-evidence.md:3` says "This is the sixth
   resubmission of Phase 1" at a commit whose own subject is "Phase 1 resubmission 7",
   and `:9-10` says "All six verdict files are in `docs/reviews/`". The commit body
   says it fixes "the two defects in `docs/reviews/phase-1-round7.md`", and no such
   file exists here or on `origin/main`; `git ls-tree origin/main docs/reviews/` lists
   seven files, `phase-1.md` and `phase-1-round2.md` through `phase-1-round6.md`. The
   review history the phase is judged against is therefore incomplete in the
   repository, and the same paragraph was failed in round six for the same kind of
   stale count.

4. **The specification still names a `Float32` bound the compiler does not enforce.**
   `docs/spec/06-lexical-structure.md:82` says "the bounds of `Float16` (±65504),
   `Float32` (±3.4e38)". The enforced bound is `3.4028234663852886e38`, stated
   correctly at `:51` and in the message; `print(3.40282346e38#Float32);` runs. A
   paragraph whose subject is which bounds are writable states one of them rounded to
   a value that is not the bound.

5. **The 64-bit message exists twice.** `compiler/src/resolver.rs:256-266` builds the
   `YEV3014` diagnostic inline with the range written out as text, and
   `outside_the_64_bit_range` at `:437-447` builds the same message from the same
   literal text. The two are character for character identical today, and nothing
   holds them together.

## What I did not check

- The Arabic source drafts under `docs/spec/source/` line by line; part 06 was checked
  against the code, which is what the phase is judged on.
- The raw text of the CI job log; the API gives the run's and each step's conclusion,
  all `success`.
- The claim that every command in the evidence was run before the push; that is a
  claim about the builder's process, not about the repository.

## Verdict

The two round-seven defects are fixed: the `Float` field is gone and `0x100#UInt8`
reports 256 in the binary, in the case and in the evidence. The suite, the map, the
diagnostics document and the version test all bite when broken, the counts are exact,
nothing is stubbed, and the declared gaps are honest.

What is left is the same defect one level out. The dead range field was removed from
`Float` and left standing in `Integer`, where it repeats four maxima and misstates two,
and the message the evidence has just described as printing the literal's value prints
its magnitude for every negated float, with no case covering that end of the type at
all. The evidence file is also a review behind and points at a verdict that was never
committed. Each is a statement in this repository that the binary does not match,
which is what this phase is accepted against.

FAIL
