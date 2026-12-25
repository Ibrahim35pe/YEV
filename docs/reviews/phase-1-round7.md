# Phase 1, round 7: the suffix range check, measured on the binary

Reviewed commit: `a0a8af3`, "Phase 1 resubmission 6: the suffix range check moved
to the checker". The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), the third
[`phase-1-round3.md`](phase-1-round3.md), the fourth
[`phase-1-round4.md`](phase-1-round4.md), the fifth
[`phase-1-round5.md`](phase-1-round5.md), and the sixth
[`phase-1-round6.md`](phase-1-round6.md). The builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, table cell and console
excerpt below comes from running the commands on a clean clone of `a0a8af3`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD            # a0a8af303301f6f296624287c6075709e74067b7
$ cargo fmt --all --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build --all-targets
$ cargo build --release
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable (2026-12-22), the toolchain the crate pins. The crate has no
dependencies, so the build needs no network.

## The suite, as I ran it

- `cargo fmt --all --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0. `cargo build --all-targets` builds.
- `cargo test` reports 100 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **127 tests, all passing**, the count the evidence states.
- `tests/conformance/cases/` holds **148 files: 74 programs (73 `.yev` and one
  `.notutf8`) and 74 expectations (52 `.err` and 22 `.out`)**. Every one runs under
  `cargo test --test conformance`.
- `bash tools/run-examples.sh` prints `6 examples passed.`
- GitHub Actions run
  [51697250914](https://github.com/Ibrahim35pe/YEV/actions/runs/51697250914) is
  `conclusion: success` on `a0a8af3`, one job, every step `success`, including the
  separate steps `Run the conformance suite` (`.github/workflows/ci.yml:38`) and
  `Run the examples against their expected output`.
- Nothing in `compiler/src`, `compiler/tests` or `tools` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no `#[ignore]`, no `FIXME`. No conformance case name
  appears as a string in `compiler/src`.

## The four round-six defects, checked

1. **The `Float32` message.** Fixed. The message now states the bound the compiler
   accepts, and the two cases exist and pass:

   ```console
   $ printf 'print(3.4028234663852886e38#Float32);' > w.yev && yev run w.yev
   340282346638528860000000000000000000000
   $ printf 'print(3.4028235e38#Float32);' > w.yev && yev run w.yev
   error[YEV3015]: the value `340282350000000000000000000000000000000` does not fit in `Float32`, which holds -3.4028234663852886e38 to 3.4028234663852886e38
   ```

   The message and the accepted maximum now agree, `f32::MAX` as an `f64`.
2. **The verdict files.** Fixed. `docs/reviews/` holds `phase-1.md` and
   `phase-1-round2.md` to `phase-1-round6.md`, and `docs/reviews/phase-1-evidence.md:1-10`
   names all six with the commit each failed and the defect count each found. I
   checked the commits (`02f9515`, `70d879c`, `0ed9f57`, `fd6cb85`, `61223e0`,
   `32de8ae`) and the counts (10, 7, 6, 1, 2, 4) against the files: both match.
3. **The identity count.** Fixed. `docs/VERSION.md:3` and `:46` say four, part 26
   §26.5 says four, and `yev --version` prints four lines.
4. **`SPEC.md`'s suffix rule.** Fixed by the behaviour change, not by an edit:
   `SPEC.md` is byte-identical between `32de8ae` and `a0a8af3`, and its sentence
   "the value must fit it" (`SPEC.md:98`) is now true, because `128#Int8` is
   refused. No edit was needed once the check saw the sign.

## The check, as the code now places it

- The lexer checks only that the suffix names an integer type and that the digits
  fit a signed 128-bit integer (`compiler/src/lexer.rs:654-687`,
  `check_integer_fits`). It no longer compares a value with a type's range.
- The checker does that, with the sign in view: `compiler/src/resolver.rs:451-470`
  (`check_integer_type`, with a `negated` argument) and `:472-484`
  (`check_float_type`, on the absolute value).
- **The type name travels; it is not re-derived.** `literal_suffix`
  (`compiler/src/lexer.rs:384-419`) resolves the written name through the table and
  returns the table's canonical name as `&'static str`; the token carries it
  (`TokenKind::IntTyped(i128, &'static str)` at `compiler/src/token.rs:16`,
  `TokenKind::FloatTyped(f64, &'static str)` at `:20`); the parser copies it into
  `Expr::IntTyped`/`Expr::FloatTyped` (`compiler/src/ast.rs:177-193`,
  `compiler/src/parser.rs:363-372`); the checker reads `type_name` from the AST.
  Nothing re-reads the source text to recover it.
- The interpreter folds a negated typed literal the same way it folds a negated
  plain one (`compiler/src/interp.rs:166-176`), so `-9223372036854775808#Int64`
  still prints its value.

## Every bound, measured

Each line was run as `printf 'print(<literal>);' > w.yev && yev run w.yev`, on the
release binary built from this commit.

| Type | Refused | Accepted |
| --- | --- | --- |
| `Int8` | `128` → `YEV3015` "holds -128 to 127"; `-129` → `YEV3015` | `-128`, `127` |
| `Int16` | `32768` → `YEV3015`; `-32769` → `YEV3015` | `-32768`, `32767` |
| `Int32` | `2147483648` → `YEV3015`; `-2147483649` → `YEV3015` | `-2147483648`, `2147483647` |
| `Int64` | `9223372036854775808` → `YEV3014`; `-9223372036854775809` → `YEV3014` | both bounds |
| `UInt8` | `256` → `YEV3015`; `-1` → `YEV3015` | `0`, `255` |
| `UInt16` | `65536` → `YEV3015` | `65535` |
| `UInt32` | `4294967296` → `YEV3015` | `4294967295` |
| `UInt64` | `18446744073709551615` → `YEV3014` | `9223372036854775807` |
| `Float16` | `65505.0` and `-65505.0` → `YEV3015` | `65504.0`, `-65504.0` |
| `Float32` | `3.4028235e38` and `-3.4028235e38` → `YEV3015` | `3.4028234663852886e38`, its negative |
| `Int128` | highest → `YEV3014`; lowest → `YEV1021` | values that fit 64 bits |
| `UInt128` | highest → `YEV1021` | values that fit 64 bits |
| `Float64`, `Decimal` | `1.7976931348623159e308` → `YEV1003` | `1.7976931348623157e308` |

The four refused bounds are the four part 06 §6.1 lists, with the codes it names.
`YEV1015` is raised nowhere and is recorded as retired with its reason at
`docs/diagnostics.md:81-83`; `YEV3015` is documented at `:116`.

Every position is guarded, not only a top-level statement: `let x = 128#Int8;`,
`var x = -128#Int8;`, `const k = 128#Int8;`, a call argument, a `return` value, a
binary operand (`print(1 + 128#Int8);`) and a parenthesized negation
(`print(-(129#Int8));`) all behave as the bound says. `print(-(128#Int8));` runs and
prints `-128`, which is the value it names.

Earlier behaviour is intact: `YEV3010`/`YEV3011`/`YEV3012`/`YEV3013` for the four
binding rules, `YEV1022` for `1.5#Int8`, `YEV1016` for `1#Byte`, `YEV1023` for
`1e`, `0b1010#UInt8` runs, Arabic identifiers run, `YEV4015` and `YEV4009` for
arithmetic that leaves the range.

The declared gaps are real: `print("a {x} b")` prints `a {x} b` (no interpolation);
a name written in NFD is refused at the combining mark with `YEV1008` (nothing is
normalized); `255#UInt8 + 1` prints `256` (a suffix has no run-time meaning);
`const k = 1 + 2;` is `YEV3013`.

## Defects that remain

### 1. The evidence says the range message prints a base-prefixed literal as written, and the binary prints its decimal value

`docs/reviews/phase-1-evidence.md:42`, the round-two defect row 4:

> The message prints the literal as written: `0x100#UInt8` reports "the value
> `0x100` does not fit in `UInt8`…". Case: `based_literal_suffix_does_not_fit`.

The binary prints the decimal value:

```console
$ printf 'print(0x100#UInt8);' > w.yev && yev run w.yev
error[YEV3015]: the value `256` does not fit in `UInt8`, which holds 0 to 255
```

The case the sentence names records the same thing, so the evidence contradicts its
own citation: line 4 of
`tests/conformance/cases/based_literal_suffix_does_not_fit.err` reads

    message: the value `256` does not fit in `UInt8`, which holds 0 to 255

and the `.err` was rewritten in this commit. At `32de8ae` it read
`code: YEV1015`, `column: 12`, `message: the value 0x100 does not fit in UInt8...`;
now it reads `code: YEV3015`, `column: 7`, and the value `256`. The behaviour round
two fixed was real, and it is gone.

The cause is the move this round is about: the token now carries the literal's
value, not the text it was written as, so `compiler/src/resolver.rs:487-499`
(`does_not_fit`) formats the decimal value. The sentence that describes the old
behaviour was left in place.
The message is still true of the value it prints; what is false is the evidence's
account of it, in a row whose whole purpose is to record that this fix holds.

### 2. `compiler/src/lexer.rs:638` still states a `Float32` bound the binary refuses, in a field nothing reads

`NumericKind::Float { max: f64, range: &'static str }` (`compiler/src/lexer.rs:599`)
still carries `"-3.4028235e38 to 3.4028235e38"` for `Float32`
(`compiler/src/lexer.rs:635-639`). That is the exact string the sixth review failed
on, and the bound it states is the one the binary refuses:

```console
$ printf 'print(3.4028235e38#Float32);' > w.yev && yev run w.yev
error[YEV3015]: the value `340282350000000000000000000000000000000` does not fit in `Float32`, which holds -3.4028234663852886e38 to 3.4028234663852886e38
```

The fix stopped the message from using it: `check_float_type` builds the range from
`max` (`compiler/src/resolver.rs:480`) and destructures the field with `..`
(`:476`), and no other code reads `range`. So the false bound is no longer printed,
but it survives in the source, unreachable and unguarded by any test, which is how
it will come back the next time someone formats a range from the table. The
neighbouring `magnitude` field (`compiler/src/lexer.rs:595`) is dead in the same
way, though the value it holds is not false.

## What I could not verify, and why

- **The inside of the CI job's log lines.** The API gives the run's conclusion and
  every step's conclusion, all `success`; I did not read the raw log text.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged part 06 against the code, which is what the phase is judged on.
- **The claim that every command in the evidence was run before the push.** That is
  a claim about the builder's process, not about the repository.

## Verdict

The compiler bug round six found is really fixed. The check lives in the checker,
the type name travels through the token and the AST, both ends of every numeric type
behave as stated with and without a suffix, the four refused bounds carry exactly
the codes claimed, the counts are exact, the suite bites, and nothing is stubbed.
Three of the four round-six defects are fixed as described, and the fourth is fixed
by the behaviour change.

Two statements are still not true. The evidence still describes the round-two
message as printing a base-prefixed literal as written, which the binary stopped
doing when the check moved, and the case it cites says so. And the wrong `Float32`
range the last review failed on is still in the source, now in a field nothing
reads. Neither is large; each is a statement the phase is accepted against.

FAIL
