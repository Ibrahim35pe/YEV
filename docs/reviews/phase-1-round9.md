# Phase 1, round 9: the code is fixed and three statements are still not true

Reviewed commit: `a2b6763`, "Phase 1 resubmission 8: one bound, one message, one
place for each". This review answers [`phase-1-round8.md`](phase-1-round8.md). The
reviews before it are in this directory as `phase-1.md` and `phase-1-round2.md`
through `phase-1-round6.md`; there is no `phase-1-round7.md` here or on
`origin/main`, which is defect 1 below. The builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, table cell and console
excerpt below comes from running the commands on a fresh clone of `a2b6763`, and the
clone was checked byte for byte against `HEAD` before the final run.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD
a2b6763b36659839fb0652056f0371f380f0fb2c
$ rustc --version && cargo --version
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
$ cargo fmt --all -- --check                  # exit 0, no output
$ cargo clippy --all-targets -- -D warnings    # exit 0, "Finished `dev` profile"
$ cargo test                                   # 127 passed, 0 failed
$ ls tests/conformance/cases | wc -l           # 154
$ bash tools/run-examples.sh                   # 6 examples passed
$ bash tools/check.sh                          # the same set, exit 0
```

`cargo test` breaks down as the evidence says: 100 unit tests, 10 CLI tests, 2
conformance tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2
reserved-word tests and 1 doctest. The case directory holds 154 files: 76 `.yev`
programs, one `.notutf8` program and 77 expectations (54 `.err`, 23 `.out`), so the
evidence's "154 files: 77 programs and 77 expectations" is right and the suite itself
refuses an unbalanced directory.

The CI run named in the submission,
<https://github.com/Ibrahim35pe/YEV/actions/runs/51699892667>, is on `a2b6763` and
concludes `success`; the API reports every step as `success`, including `Run the
conformance suite` and `Run the examples against their expected output`.

## The five round-eight defects

**1. `magnitude` is gone, and no other bound sits unread.** `NumericKind::Integer`
is now `Integer { min: i128, max: i128 }` (`compiler/src/lexer.rs:588-596`) and the
table at `:616-629` passes two values. `check_integer_type` reads both
(`compiler/src/resolver.rs:454-470`): `signed < min || signed > max`, and the range
string is built from the same two fields at `:469`. `grep -rn magnitude compiler/`
finds the word only in the `Float` variant's doc comment, where "the largest
magnitude it holds" is true of a symmetric float range. No other bound exists to fall
out of step: the two variants are the only bound table in the crate, and the struct's
other field, `name`, is read at `lexer.rs:405`.

**2. A negated typed float reports its signed value.** `compiler/src/resolver.rs:297-303`
handles `Neg` in front of a `FloatTyped` and passes `-value` to the check. Run on the
clone:

```console
$ printf 'print(-65505.0#Float16);' > w.yev && ./target/debug/yev run w.yev
error[YEV3015]: the value `-65505` does not fit in `Float16`, which holds -6.5504e4 to 6.5504e4
$ printf 'print(-3.5e38#Float32);' > w.yev && ./target/debug/yev run w.yev
error[YEV3015]: the value `-350000000000000000000000000000000000000` does not fit in `Float32`, which holds -3.4028234663852886e38 to 3.4028234663852886e38
```

Both sides of both floats now have a case: refused `float16_negative_upper_bound`,
`float32_negative_upper_bound`, `float16_upper_bound`, `float32_upper_bound`;
accepted `negative_bounds` (`-128#Int8`, `-32768#Int16`, `-2147483648#Int32`,
`-65504.0#Float16`, `-3.4e38#Float32`) and `literal_suffixes`. The defect is closed.

**3. The evidence names the review it answers.** `docs/reviews/phase-1-evidence.md:3`
names `phase-1-round8.md` and commit `264697f`, and the file keeps no count of
reviews. That part of the defect is closed; the list that replaces the count is
still wrong, which is defect 1 below.

**4. Part 06 states the `Float32` bound the compiler enforces.**
`docs/spec/06-lexical-structure.md:51` says 3.4028234663852886e38,
`compiler/src/lexer.rs:627` is `3.402_823_466_385_288_6e38`, and the binary agrees in
both directions:

| Program | Result |
| --- | --- |
| `print(3.4028234663852886e38#Float32);` | runs, prints `340282346638528860000000000000000000000` |
| `print(3.4028235e38#Float32);` | `YEV3015`, message names -3.4028234663852886e38 to 3.4028234663852886e38 |

**5. The `YEV3014` message has one definition.** `outside_the_64_bit_range`
(`compiler/src/resolver.rs:438-448`) is the only place the message is built. It is
called at `:258`, `:267`, `:293` and `:313`, and the inline copy is gone. The
defect is closed; the evidence's description of it is defect 2 below.

## The rest of the bound table, re-run

Every bound the evidence and part 06 name was written into a program and run against
`./target/debug/yev`:

| Program | Result |
| --- | --- |
| `print(-9223372036854775808);` | prints `-9223372036854775808` |
| `print(9223372036854775807 + 1);` | `YEV4015` integer overflow in `+` |
| `print(-9223372036854775809#Int64);` | `YEV3014`, message names the literal |
| `print(18446744073709551615#UInt64);` | `YEV3014` |
| `print(170141183460469231731687303715884105727#Int128);` | `YEV3014` |
| `print(-170141183460469231731687303715884105728#Int128);` | `YEV1021` |
| `print(340282366920938463463374607431768211455#UInt128);` | `YEV1021` |
| `print(-128#Int8);` / `print(128#Int8);` | prints `-128` / `YEV3015`, "-128 to 127" |
| `print(-1#UInt8);` / `print(0#UInt8);` | `YEV3015`, "0 to 255" / prints `0` |
| `print(65505.0#Float16);` / `print(-65505.0#Float16);` | `YEV3015` / `YEV3015`, "-65505" |
| `print(0x100#UInt8);` | `YEV3015`, "the value `256`" |
| `print(1e309#Float64);` | `YEV1003` at the lexer |

`print(--65505.0#Float16);` reports "-65505" too: the checker refuses the inner
literal `-65505.0#Float16`, whose value is -65505, and the outer minus is arithmetic
that never runs. That is the value of the literal being checked, so it is not a
defect, but it is why no case writes a doubly negated literal.

## The checks have teeth

Five checks the evidence invites a reviewer to break were broken, and each failed as
claimed; the tree was restored and then checked byte for byte against `HEAD`:

- moving `literal_suffixes` to the negative column of
  `docs/spec/conformance/README.md` made `conformance_map` fail with "`YEV-LEX-07`:
  `literal_suffixes` is on the negative side but it is a program that must run";
- adding a word to the §6.2 table in part 06 alone made
  `the_reserved_list_matches_part_06_section_6_2` fail;
- changing `LANGUAGE_VERSION` in `compiler/src/lib.rs` made
  `version_and_help_are_available` fail;
- changing `Int8`'s minimum from -128 to -127 in `lexer.rs` made `int8_lower_bound`
  fail on the message, so the new bound table is pinned at its lower end too;
- changing "does not fit in" to "does not fit inside" in `resolver.rs` made
  seventeen conformance cases fail on the message, so the `YEV3015` text is pinned.

Nothing in `compiler/` is stubbed: no `todo!`, `unimplemented!`, `#[ignore]`,
`allow(dead_code)` or hard-coded program output, no test that asserts a constant it
also defines, and the conformance harness runs `yev::run` on each case and compares
code, line, column and message. The examples are ordinary programs: `primes` prints
the 15 primes below 50 and `temperature` truncates `-7 / 2` to `-3`. The gaps the
evidence declares are honest: `print("a {x} b")` prints the braces literally, a
`const` still needs a literal (`YEV3013`), and no normalization or confusable warning
exists.

## Defects

1. **The evidence lists a verdict that is not in the repository.**
   `docs/reviews/phase-1-evidence.md:4-6` says "Earlier reviews are in this
   directory: `phase-1.md`, `phase-1-round2.md`, ... `phase-1-round6.md` and
   `phase-1-round7.md`". There is no `phase-1-round7.md`: `ls docs/reviews/` lists
   eight files without it, `git ls-tree origin/main docs/reviews/` lists the same
   eight, and `git log --all -- docs/reviews/phase-1-round7.md` is empty, so it was
   never committed on any branch. Round eight failed this same paragraph for citing a
   verdict that is not in the repository; the paragraph was rewritten and the citation
   was kept.

2. **The evidence's count of the `YEV3014` call sites is wrong.**
   `docs/reviews/phase-1-evidence.md:43` says "One function,
   `outside_the_64_bit_range`, and both call sites use it", and the commit message
   repeats "used by both call sites". `grep -rn outside_the_64_bit_range
   compiler/src/` finds four calls, at `compiler/src/resolver.rs:258`, `:267`, `:293`
   and `:313`, plus the definition at `:438`. The message is defined once, which is
   what round eight asked for, but the sentence that describes the fix carries a
   hand-maintained count that is not true of the code.

3. **Part 06 says both ends of every type have a case, and they do not.**
   `docs/spec/06-lexical-structure.md:43-45`: "Both ends of every type are therefore
   guarded, and each has a case", followed by the list that starts `int8_upper_bound`.
   The guard is real for every type, but no case pins the lower end of any unsigned
   type: there is no `uint8_lower_bound`, `uint16_lower_bound` or `uint32_lower_bound`,
   and no case anywhere writes a negative literal with an unsigned suffix, although
   `print(-1#UInt8);` is refused with `YEV3015`, "0 to 255". `Float64` and `Decimal`
   have no case at either end, and cannot: a literal beyond `f64::MAX` is refused by
   the lexer as `YEV1003` (`print(1e309#Float64);`), so their `YEV3015` never fires.
   The list the sentence points at also omits `float16_negative_upper_bound` and
   `float32_negative_upper_bound`, the two cases this commit added for the ends it is
   talking about.

## What I did not check

- The Arabic source drafts under `docs/spec/source/` line by line; part 06 was checked
  against the code, which is what the phase is judged on.
- The raw text of the CI job log; the API gives the run's and each step's conclusion,
  all `success`.
- The claim that every command in the evidence was run before the push; that is a
  claim about the builder's process, not about the repository.

## Verdict

Every code defect round eight named is fixed. `magnitude` is gone with both bounds
read, a negated typed float reports its signed value with cases on both sides,
part 06 states and the compiler enforces 3.4028234663852886e38, and the `YEV3014`
message has one definition. The suite, the map, the diagnostics document, the
reserved-word list and the version test all bite when broken, the counts are exact,
nothing is stubbed, and the declared gaps are honest.

What is left is the same failure earlier rounds found in the same places:
statements in the repository that the repository contradicts. The evidence
lists a verdict file that was never committed and counts four call sites as two, and
part 06 claims a case for both ends of every type when five of the fourteen types
have no case for one end and two have none at all. Each is one line to fix, and none
of them is a behaviour change; they are still statements a reader is asked to believe,
which is what this phase is accepted against.

FAIL
