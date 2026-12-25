# Phase 1, round 5: the corrected bound statement, checked against the compiler

Reviewed commit: `61223e0`, "Phase 1 resubmission 4: the integer limit stated
completely". The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), the third
[`phase-1-round3.md`](phase-1-round3.md), the fourth
[`phase-1-round4.md`](phase-1-round4.md), and the builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, every table cell and every
console excerpt below comes from running the commands on a clean clone of `61223e0`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD            # 61223e0465f2958b47cb09a9ea2c6a857ef86c31
$ cargo fmt --all -- --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build --all-targets
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable with `rustfmt` 1.12.0 and `clippy` 0.1.101, the toolchain the
crate pins. The crate has no dependencies, so the build needs no network. Every
experiment that breaks a test was made by editing one file in this clone and then
restoring it; `git status --porcelain` shows nothing but this review file at the end,
so the tree this review describes is the commit.

## The suite, as I ran it

- `cargo fmt --all -- --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0. `cargo build --all-targets` builds.
- `cargo test` reports 100 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **127 tests, all passing**. That is the count the evidence
  states at `docs/reviews/phase-1-evidence.md:29-30`.
- `tests/conformance/cases/` holds **122 files: 61 programs (60 `.yev` and one
  `.notutf8`) and 61 expectations (39 `.err` and 22 `.out`)**. The runner in
  `compiler/tests/conformance.rs` compiles and runs each program and compares either
  the exact standard output or the diagnostic's code, line, column and message. A
  case with no expectation fails the suite, and `every_expectation_belongs_to_a_case`
  fails on an orphaned expectation.
- `bash tools/run-examples.sh` prints `6 examples passed.`
- GitHub Actions run
  [51694195982](https://github.com/Ibrahim35pe/YEV/actions/runs/51694195982) is
  `conclusion: success` on `61223e0`, one job, every step green including the two
  separate steps `Run the conformance suite` and `Run the examples against their
  expected output`. The conformance step is at `.github/workflows/ci.yml:38`, as the
  evidence says.
- **57 codes** are raised in the five source files the document test reads, and **60**
  are documented: the 57 plus the retired `YEV1004`, `YEV1007` and `YEV1020`. I
  enumerated them myself with `grep -ohE 'YEV[0-9]{4}'`; the sets agree.
- Nothing in `compiler/src` or `compiler/tests` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no `#[ignore]`, no `FIXME`. No code path in
  `compiler/src` keys on a case name or on an expected output: no case name from
  `tests/conformance/cases/` appears in any source file, and the only `.yev` strings
  in `compiler/src` are unit-test fixtures.

## The bound statement, measured on the built binary

This is the round-four defect, so I measured every bound of every type the paragraph
names, minimum and maximum, with a suffix and without one, on the binary built from
this commit (`printf 'print(<literal>);' > w.yev && yev run w.yev`):

| Type | lowest, `#Type` / bare | highest, `#Type` / bare |
| --- | --- | --- |
| `Int8` | `-128` runs, prints `-128` / runs | `127` runs, prints `127` / runs |
| `Int16` | `-32768` runs / runs | `32767` runs / runs |
| `Int32` | `-2147483648` runs / runs | `2147483647` runs / runs |
| `Int64` | `-9223372036854775808` runs / runs | `9223372036854775807` runs / runs |
| `Int128` | `-170141183460469231731687303715884105728` → `YEV1021` / `YEV1021` | `170141183460469231731687303715884105727` → `YEV3014` / `YEV3014` |
| `UInt8` | `0` runs / runs | `255` runs / runs |
| `UInt16` | `0` runs / runs | `65535` runs / runs |
| `UInt32` | `0` runs / runs | `4294967295` runs / runs |
| `UInt64` | `0` runs / runs | `18446744073709551615` → `YEV3014` / `YEV3014` |
| `UInt128` | `0` runs / runs | `340282366920938463463374607431768211455` → `YEV1021` / `YEV1021` |

`Int` and `UInt` behave exactly as `Int64` and `UInt64`: `-9223372036854775808#Int`
and `9223372036854775807#Int` run, and `18446744073709551615#UInt` is `YEV3014`.

Exactly four bounds are unwritable, and each is refused with the code the paragraph
claims for it: `Int128`'s lowest (`YEV1021`), `Int128`'s highest (`YEV3014`),
`UInt64`'s highest (`YEV3014`), `UInt128`'s highest (`YEV1021`). Every other bound of
every implemented integer type is writable. The round-four defect is fixed in part 06.

The edges around the limits, measured:

| Program | Result |
| --- | --- |
| `print(9223372036854775807#UInt64);` | runs, prints `9223372036854775807` |
| `print(9223372036854775808#UInt64);` | `YEV3014` |
| `print(-9223372036854775808#Int64);` | runs, prints `-9223372036854775808` |
| `print(-9223372036854775809#Int64);` | `YEV1015` (the magnitude is beyond `Int64`'s own) |
| `print(-9223372036854775809#Int128);` | `YEV3014` |
| `print(170141183460469231731687303715884105727#UInt128);` | `YEV3014` |
| `print(-170141183460469231731687303715884105729#Int128);` | `YEV1021` |
| `print(128#Int8);` | runs, prints `128`, which is the magnitude rule at part 06:40-43 and the type checker's question in Phase 2 |

The compiler holds no value outside the 64-bit range by accident: arithmetic that
leaves it is refused at run time, `print(9223372036854775807 + 1);` → `YEV4015` and
`print(--9223372036854775808);` → `YEV4009`, so nothing wraps silently.

## The `YEV3014` message, both directions

```
$ printf 'print(9223372036854775808);' > w.yev && yev run w.yev
error[YEV3014]: the literal `9223372036854775808` is outside the range this compiler
holds, -9223372036854775808 to 9223372036854775807: a value that wide needs the
128-bit types, which arrive with the type system

$ printf 'print(-9223372036854775809);' > w.yev && yev run w.yev
error[YEV3014]: the literal `9223372036854775809` is outside the range this compiler
holds, -9223372036854775808 to 9223372036854775807: a value that wide needs the
128-bit types, which arrive with the type system
```

Both statements are true: `9223372036854775808` is above the stated maximum, and
`9223372036854775809` is above it too. The old message told a user who had written a
minus sign to write a minus sign; this one does not, and the two cases differ only in
the sign the message cannot show, because the span covers the digits. That is honest.
The span points at the digits in both cases (`1:7` and `1:8`).

## Experiments that show the suite is not decorative

Each change below turned a test red, and each file was restored afterwards.

| Change | Result |
| --- | --- |
| append a line to `tests/conformance/cases/print_text.out` | `print_text: output differs` |
| change `let_reassignment.err` from `YEV3010` to `YEV3011` | `let_reassignment: code YEV3010 (expected YEV3011)` |
| move `int128_below_int64` to the positive side of the map | `YEV-LEX-07: int128_below_int64 is on the positive side but its expectation is a rejection` |
| change `LANGUAGE_VERSION` in `compiler/src/lib.rs:41` to `"0.2"` | the CLI test fails with the whole stdout compared, left `language 0.2…` against right `language 0.1…` |
| change `CHANNEL` in `compiler/src/lib.rs` to `"stable"` | the CLI test fails on the fourth line |
| delete `YEV4007` from the pair table in `docs/diagnostics.md` | `the table lists the codes {"YEV3005", "YEV4006"}, which do not report one message` |

The earlier behaviour still holds, checked on the binary: `let x = 1; x = 2;` →
`YEV3010`; `var x = 1; x = 2;` prints `2`; a parameter assignment → `YEV3011`;
`const k = 7;` runs, `k = 8;` → `YEV3012`, `const k = 1 + 2;` → `YEV3013`;
`let state = 1;` → `YEV1010`; `"""` multi-line text, `1.5e2`, `2e-2`, `1E3`,
`1e` → `YEV1023`, `0b1010#UInt8`, `0x100#UInt8` → `YEV1015` with the literal as
written, `1#Byte` → `YEV1016`, `1.5#Int8` → `YEV1022`, `70000.0#Float16` and
`1e39#Float32` → `YEV1015`, Arabic identifiers, and `🎉` as a name → `YEV1008`.

## Defects that remain

### 1. The evidence file still says one bound is unwritable, and four are

`docs/reviews/phase-1-evidence.md:23`:

> `int128_minimum` records the one bound that is not writable yet.

Four bounds are not writable, as the table above measures and as the same file says
at `:60`, `:66` and `:76`: `Int128`'s lowest (`YEV1021`), `Int128`'s highest
(`YEV3014`), `UInt64`'s highest (`YEV3014`) and `UInt128`'s highest (`YEV1021`). The
sentence is the round-four claim, in the one place the fix did not reach: it is
unchanged from `fd6cb85` (`git show fd6cb85:docs/reviews/phase-1-evidence.md`, line
22), where the same sentence appeared beside the spec paragraph the last review
failed. Part 06 no longer says it; the evidence file, which is the document the phase
is accepted against, still does.

### 2. Part 06 says a literal outside the 64-bit range is refused with `YEV3014`, and a literal beyond 128 bits is not

`docs/spec/06-lexical-structure.md:58-60`:

> **A value a program can hold is a 64-bit signed integer**, so a literal whose value
> falls outside −9223372036854775808 to 9223372036854775807 is refused with
> `YEV3014` even when the type its suffix names would hold it.

That is not true of every such literal. One whose magnitude is beyond
170141183460469231731687303715884105727 is refused with `YEV1021`, as the next
bullet says at `:66-67`, and as the binary does:

```console
$ printf 'print(340282366920938463463374607431768211455);' > w.yev && yev run w.yev
error[YEV1021]: the value `340282366920938463463374607431768211455` is larger than this compiler can hold: integer literals go up to 128 bits
```

So the two bullets of a paragraph introduced as "the two limits, stated once and
completely" (`:55`) assign two different codes to the same literal. The first bullet
needs its scope: a literal the lexer holds, whose value is outside the 64-bit range.

The same gap reaches the evidence's coverage claim. `docs/reviews/phase-1-evidence.md:60`
and `:66` say the five cases "pin every bound the paragraph names", and `:72-73` of
part 06 says the paragraph "names every one of them". The bounds of `Int128`'s
maximum and of a `UInt128` value between 9223372036854775807 and
170141183460469231731687303715884105727 are named only by the phrase "everything
above 9223372036854775807" (`:61`), and no conformance case writes either: the only
cases that carry a 128-bit bound are `int128_minimum`, `uint128_maximum` and
`int128_below_int64`, which pin the two `YEV1021` ends and the `YEV3014` side below
zero. Both are `YEV3014` on the binary (measured above), so the statement is right and
the suite does not hold it.

## What I could not verify, and why

- **The inside of the CI job's log lines.** The API gives the run's conclusion and
  each step's conclusion, all `success`, which is what the evidence claims; I did not
  read the raw log text.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged part 06 against the code, which is what the phase is judged on.

## Verdict

The harness is real, the counts are exact, the tests bite, nothing is stubbed, and
the round-four defect is fixed where it was found: part 06 §6.1 now states both
limits, and every bound of every type it names behaves as it says, measured bound by
bound with and without a suffix. The `YEV3014` message is true for a positive literal
above the range and for a negative one below it.

Two false statements remain, both about this same paragraph. The evidence file still
says `int128_minimum` records "the one bound that is not writable yet" when four
bounds are, which is the round-four claim surviving in the document the phase is
accepted against. And part 06's first bullet assigns `YEV3014` to every literal
outside the 64-bit range, while a literal beyond 128 bits is `YEV1021` by the second
bullet, and no case writes the two bounds that gap leaves unpinned.

FAIL
