# Phase 1, round 6: every bound run through the binary, and what the binary still contradicts

Reviewed commit: `32de8ae`, "Phase 1 resubmission 5: every refused bound named, and
the two missing cases". The first review is [`phase-1.md`](phase-1.md), the second
[`phase-1-round2.md`](phase-1-round2.md), the third
[`phase-1-round3.md`](phase-1-round3.md), the fourth
[`phase-1-round4.md`](phase-1-round4.md), and the fifth
[`phase-1-round5.md`](phase-1-round5.md). The builder's account is
[`phase-1-evidence.md`](phase-1-evidence.md).

This review was written by an independent task that built nothing in this phase and
took nothing in the evidence file on trust. Every number, table cell and console
excerpt below comes from running the commands on a clean clone of `32de8ae`.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git rev-parse HEAD            # 32de8ae53d168a31d72880da1cb5131592783bc4
$ cargo fmt --all --check
$ cargo clippy --all-targets -- -D warnings
$ cargo build --all-targets
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable, rustfmt 1.12.0, clippy 0.1.101, the toolchain the crate pins.
The crate has no dependencies, so the build needs no network. Every experiment below
that breaks a test was made by editing one file in this clone and restoring it
afterwards; `git status --porcelain` shows nothing but this review file at the end,
so the tree this review describes is the commit.

## The suite, as I ran it

- `cargo fmt --all --check` exits 0. `cargo clippy --all-targets -- -D warnings`
  exits 0. `cargo build --all-targets` builds.
- `cargo test` reports 100 unit tests, 0 in the binary, 10 CLI tests, 2 conformance
  tests, 3 map tests, 6 diagnostics-document tests, 3 example tests, 2 reserved-word
  tests and 1 doctest: **127 tests, all passing**, which is the count the evidence
  states at `docs/reviews/phase-1-evidence.md:31-32`.
- `tests/conformance/cases/` holds **126 files: 63 cases (62 `.yev` and one
  `.notutf8`) and 63 expectations (41 `.err` and 22 `.out`)**. The runner in
  `compiler/tests/conformance.rs` runs each program and compares either the exact
  standard output or the diagnostic's code, line, column and message; a case with no
  expectation fails the suite, and `every_expectation_belongs_to_a_case` fails on an
  orphaned expectation.
- `bash tools/run-examples.sh` prints `6 examples passed.`
- GitHub Actions run
  [51695110055](https://github.com/Ibrahim35pe/YEV/actions/runs/51695110055) is
  `conclusion: success` on `32de8ae`, one job, every step green including the
  separate steps `Run the conformance suite` and `Run the examples against their
  expected output`.
- **57 codes** are raised in the five source files the document test reads, and **60**
  distinct codes appear in `docs/diagnostics.md`: the 57 plus the retired `YEV1004`,
  `YEV1007` and `YEV1020`. Enumerated here with `grep -ohE 'YEV[0-9]{4}'`; the sets
  agree.
- Nothing in `compiler/src` or `compiler/tests` is a stub: no `todo!`, no
  `unimplemented!`, no `dbg!`, no `#[ignore]`, no `FIXME`. No conformance case name
  appears as a string in `compiler/src`, and the only `.yev` strings there are unit-test
  fixtures.

## The two round-five defects

1. **The evidence no longer says one bound is unwritable.** The requirement row at
   `docs/reviews/phase-1-evidence.md:25` names all four refused bounds with a case for
   each, and the table of what is not built at `:88` says the same thing as part 06.
   The old sentence is gone.
2. **Part 06 scopes the first limit to literals the lexer can hold.**
   `docs/spec/06-lexical-structure.md:58-64` states the two rules separately, the
   first "applies to a value the lexer can hold; one it cannot hold is refused
   earlier, by the second rule", and the table at `:68-73` lists exactly four bounds
   with the code for each. The two cases the previous review found missing exist and
   pass: `int128_maximum` (`YEV3014`) and `uint128_above_int64` (`YEV3014`).

Both defects are fixed. What follows is measured on the built binary.

## Every bound the paragraph names, measured

Each line was run as `printf 'print(<literal>);' > w.yev && yev run w.yev`.

| Bound | Literal | Result |
| --- | --- | --- |
| `Int8` lowest / highest | `-128#Int8` / `127#Int8` | runs, prints `-128` / `127` |
| `Int16` lowest / highest | `-32768#Int16` / `32767#Int16` | runs, prints `-32768` / `32767` |
| `Int32` lowest / highest | `-2147483648#Int32` / `2147483647#Int32` | runs, prints `-2147483648` / `2147483647` |
| `Int64` lowest / highest | `-9223372036854775808#Int64` / `9223372036854775807#Int64` | runs, prints both bounds; both also run with no suffix |
| `UInt8` / `UInt16` / `UInt32` zero and highest | `0#UInt8` … `4294967295#UInt32` | all six run and print their value |
| `UInt64` lowest and the top it may hold | `0#UInt64` / `9223372036854775807#UInt64` | run, print `0` / `9223372036854775807` |
| `Float16` | `65504.0#Float16`, `-65504.0#Float16` | run, print `65504` / `-65504` |
| `Float32` | `3.4e38#Float32`, `-3.4e38#Float32` | run, print `3.4e38` / `-3.4e38` in full |
| `Float64` and `Decimal` | `1.7976931348623157e308#Float64`, `…#Decimal` | run and print the value |
| `UInt64` highest | `18446744073709551615#UInt64` | `YEV3014` |
| `Int128` highest | `170141183460469231731687303715884105727#Int128` | `YEV3014` |
| `Int128` lowest | `-170141183460469231731687303715884105728#Int128` | `YEV1021` |
| `UInt128` highest | `340282366920938463463374607431768211455#UInt128` | `YEV1021` |

The edges around them: `9223372036854775808#UInt64` → `YEV3014`,
`-9223372036854775809#Int64` → `YEV1015`, `9223372036854775808` and
`-9223372036854775809` bare → `YEV3014`, `170141183460469231731687303715884105728`
bare → `YEV1021`, `256#UInt8`, `65536#UInt16`, `4294967296#UInt32`, `-129#Int8` →
`YEV1015`, `65505.0#Float16` and `3.5e38#Float32` → `YEV1015`, `1.8e308#Float64` →
`YEV1003`. `print(128#Int8)` runs and prints `128`, which is the magnitude rule at
`docs/spec/06-lexical-structure.md:40-43`. Arithmetic cannot leave the range
silently: `print(9223372036854775807 + 1)` → `YEV4015`,
`print(--9223372036854775808)` → `YEV4009`.

So the four refused bounds, their codes, and every writable bound the paragraph names
all match the binary. The paragraph's statement about them is true. One bound
statement elsewhere is not; it is defect 1 below.

## Earlier behaviour, checked on the binary

`let x = 1; x = 2;` → `YEV3010`; `var x = 1; x = 2;` prints `2`; assigning to a
parameter → `YEV3011`; `const k = 7;` runs, `k = 8;` → `YEV3012`, `const k = 1 + 2;`
→ `YEV3013`; `let state = 1;` → `YEV1010`; `"""` multi-line text keeps its line
breaks; `1.5e2`, `2e-2`, `1E3` print `150`, `0.02`, `1000` and `1e` → `YEV1023`;
`0b1010#UInt8` runs, `0x100#UInt8` → `YEV1015` with the literal as written;
`1#Byte` → `YEV1016`; `1.5#Int8` → `YEV1022`; `70000.0#Float16` and `1e39#Float32`
→ `YEV1015`; Arabic identifiers work and `🎉` as a name → `YEV1008`.

The two declared gaps are real: `print("a {x} b")` prints `a {x} b` (no
interpolation), and a name written in NFD is refused at the combining mark
(`YEV1008`), so nothing is normalized.

## Experiments that show the suite is not decorative

Each change below turned a test red, and each file was restored afterwards.

| Change | Result |
| --- | --- |
| append a line to `tests/conformance/cases/print_text.out` | `print_text: output differs` |
| change `let_reassignment.err` from `YEV3010` to `YEV3011` | `let_reassignment: code YEV3010 (expected YEV3011)` |
| delete `tests/conformance/cases/int128_maximum.yev` | `every_expectation_belongs_to_a_case` and the map's `every_named_case_exists_on_the_side_it_is_named` fail |
| move `int128_maximum` to the positive side of the map | `int128_maximum is on the positive side but its expectation is a rejection` |
| add a `YEV-LEX-99` row to the map | `the_map_names_every_rule_and_only_real_rules` fails |
| delete `state` from the compiler's reserved list | `the_reserved_list_matches_part_06_section_6_2` fails |
| add `widget` to the compiler's reserved list | the same test fails on the other direction |
| change `LANGUAGE_VERSION` in `compiler/src/lib.rs:41` to `"0.2"` | `version_and_help_are_available` fails on the whole of stdout |
| delete `YEV4007` from the pair table in `docs/diagnostics.md` | `one_message_gets_one_code_except_the_listed_groups` fails |
| change a code in `compiler/src/lexer.rs` to an undocumented `YEV1099` | both code-set tests fail |

## Defects that remain

### 1. The `Float32` message states a maximum the compiler refuses

`compiler/src/lexer.rs:613-616` gives `Float32` a maximum of `3.4028234663852886e38`
and a range string of `"-3.4028235e38 to 3.4028235e38"`, which is what every
`YEV1015` for `Float32` prints. The literal that string names is refused:

```console
$ printf 'print(3.4028235e38#Float32);' > w.yev && yev run w.yev
error[YEV1015]: the value `3.4028235e38` does not fit in `Float32`, which holds -3.4028235e38 to 3.4028235e38
```

A reader who writes the maximum the message prints is told, in the same sentence,
that the value does not fit the range that sentence states. `3.40282346e38` and
`3.4028234663852886e38` run, so the accepted maximum is the one in the code, not the
one in the message: the printed bound is about 3.4e31 too high. `docs/diagnostics.md:66`
documents this message as "the value `<value>` does not fit in `<type>`, which holds
`<min>` to `<max>`", and the document's rule 4 makes the message part of the
contract. This is the same class of defect the fourth review failed on (a range
message that was not true of the value it printed); `Float16` (`-65504 to 65504`,
`65504.0` accepted) and `Float64`/`Decimal` (their printed maximum is accepted) are
correct.

### 2. The evidence says there is no fifth verdict file, and there is one

`docs/reviews/phase-1-evidence.md:8-10`:

> the fifth failed `61223e0` with two, and its findings came in the review message
> rather than as a file, so there is no fifth verdict document to commit. The four
> verdict files that exist are committed unchanged.

At this commit five verdict files exist. `docs/reviews/phase-1-round5.md` was added
in `c444317`, the parent of `32de8ae`, and `git ls-tree --name-only 32de8ae
docs/reviews/` lists it beside the other five. The sentence was written in this
commit (`git show 32de8ae -- docs/reviews/phase-1-evidence.md`), not inherited, so
the file's own account of the directory it sits in is wrong.

### 3. `docs/VERSION.md` says three identities and lists four

`docs/VERSION.md:3`: "`yev --version` reports three separate identities, because they
are three separate things", followed by a table of four (`language`, `compiler`,
`edition`, `channel`), and `:46`: "a change to any of the three identities is a
visible, deliberate change". The binary prints four lines, `compiler/tests/cli.rs`
compares all four, and the evidence requires all four at
`docs/reviews/phase-1-evidence.md:20` and calls them "four identities" at `:99`. The
count is stale from before the channel was added.

### 4. `SPEC.md` states a suffix rule the binary does not apply

`SPEC.md:97-98`: "**Numeric suffixes** fix a literal's type … The name must be a
numeric type and the value must fit it." `print(128#Int8);` runs and prints `128`;
so do `32768#Int16` and `2147483648#Int32`. The compiler checks the magnitude so the
lowest value of each signed type stays writable, and part 06 §6.1 says so at
`:40-43`, but `SPEC.md` states the rule without that qualification in a document
that claims to "describe what exists today, exactly" (`SPEC.md:69-70`). `SPEC.md` does
subordinate itself to `docs/spec/` where the two disagree, so this is a documentation
fix, not a behaviour change; it is still a statement the binary contradicts.

## What I could not verify, and why

- **The inside of the CI job's log lines.** The API gives the run's conclusion and
  each step's conclusion, all `success`, which is what the evidence claims; I did not
  read the raw log text.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged part 06 against the code, which is what the phase is judged on.
- **The claim that every command in the evidence was run before the push.** That is
  a claim about the builder's process, not about the repository.

## Verdict

The harness is real, the counts are exact, the tests bite in both directions, nothing
is stubbed, the two round-five defects are fixed, and every bound of every type the
paragraph names behaves as the paragraph says, measured bound by bound with and
without a suffix. The four refused bounds carry exactly the codes claimed.

What is left is the same kind of defect as before, one level out. The `Float32`
diagnostic prints a maximum the compiler rejects, so a user who follows the message
cannot write the value it names; that is a bound claim the binary contradicts, in the
one area this round exists to settle. The evidence file also misstates its own
directory, and two documents carry counts and a rule the implementation does not
match. None of these is large; each is a statement that is not true, which is what
this phase is accepted against.

FAIL
