# Phase 1 review: the specification baseline and the conformance harness

Reviewed commit: `02f9515`, "Phase 1: literal suffixes, multi-line text, the
requirement map, the evidence file".

This review was written by an independent task that built nothing in this phase.
Every number below comes from running the commands on a clean clone of that commit.
The builder's summary in [`phase-1-evidence.md`](phase-1-evidence.md) was treated as
a claim to check, not as evidence.

## How this was reproduced

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ git checkout 02f9515
$ cargo fmt --all -- --check
$ cargo clippy --all-targets -- -D warnings
$ cargo test
$ bash tools/run-examples.sh
```

Rust 1.101.0 stable with `rustfmt` and `clippy`, no network, no dependency to fetch
(the crate has none).

## What I verified

- **Formatting and linting.** `cargo fmt --all -- --check` exits 0.
  `cargo clippy --all-targets -- -D warnings` exits 0. The build is clean.
- **The suite, and its counts.** `cargo test` reports 98 unit tests, 0 in the
  binary, 10 CLI tests, 2 conformance tests, 3 map tests, 4 diagnostics-document
  tests, 3 example tests and 1 doctest: 121 tests, all passing. That is exactly the
  count the evidence states.
- **The conformance suite is real.** `compiler/tests/conformance.rs:100-185`
  compiles and runs each of the 42 programs through the compiler and compares either
  the exact standard output or the diagnostic's code, line, column and message. I
  re-ran every case. There are 42 programs and 42 expectations, 84 files, all
  passing.
- **The examples.** `bash tools/run-examples.sh` prints `6 examples passed`, each
  output equal to `examples/expected/<name>.out`.
- **The map test can fail.** In a scratch copy I removed the `YEV-LEX-04` row from
  `docs/spec/conformance/README.md`; `cargo test --test conformance_map` failed with
  `rules with no map row: ["YEV-LEX-04"]`. Naming a case that does not exist failed
  with that case's name. The test reads the specification text, not a list inside
  the test.
- **The reserved words.** The 71-word list in `compiler/src/lexer.rs` plus the 7
  implemented keywords covers all 78 words of part 06 §6.2, and contains no word
  §6.2 does not list. `yev run tests/conformance/cases/reserved_word_as_name.yev`
  prints `error[YEV1010]` at `2:5`, as the evidence says.
- **The version report.** `yev --version` prints `language 0.1`, `compiler 0.1.0`,
  `edition 2026`; `compiler/tests/cli.rs:115` pins the three lines.
- **Continuous integration.** Run 51686678236 is green on `02f9515`: one job,
  "format, lint, build, test", 18 s. `Run the conformance suite` is its own step at
  `.github/workflows/ci.yml:38`. Every step reproduced locally passes.
- **The Q-12 decision is the author's.** The conversation of 25 December 2026 at
  1:07 records him writing «لا امشي بنفس الوثيقتين اللغة انجليزي», which is what
  `docs/spec/OPEN-QUESTIONS.md` Q-12 and part 06 §6.2 record.
- **No simulation.** There is no mock, stub, `todo!`, `unimplemented!` or hard-coded
  expected output in `compiler/src`. Every `.out` file is what the compiler really
  prints; I re-ran all of them. The "deliberately does not build" table
  (`docs/reviews/phase-1-evidence.md:40-46`) matches the code: no interpolation, no
  normalization, no runtime type from a suffix, no `const`, no second
  implementation.

## What I could not verify, and why

- **The inside of the CI job.** The public run page shows the run's result and
  duration, not the per-step log. I reproduced every step locally instead, and they
  pass, so the claim stands, but I did not read the CI log lines themselves.
- **The Arabic source drafts** under `docs/spec/source/`, line by line. I checked the
  merged parts the phase touches (06, 07 §7.1, 23 §23.1, 26, 03 §3.5) against the
  code; I did not re-read the drafts to look for a requirement the merge dropped.

## Defects

### 1. A float suffix is never checked against the type's range, though the sentence this commit added says it must be

Part 06 §6.1 (`docs/spec/06-lexical-structure.md:37-38`, new in this commit): "A
suffix MUST name a numeric type from part 07 §7.1, and the value MUST fit it
(`YEV1015`)."

`compiler/src/lexer.rs:359-370` handles every float type with one check only, that
the literal has a fractional part. There is no range check.

```console
$ printf 'print(70000.0#Float16);\n' > t.yev && yev run t.yev
70000                                   # binary16 holds up to 65504
$ printf 'print(1000…(41 digits).0#Float32);\n' > t.yev && yev run t.yev
100000000000000000000000000000000000000000   # binary32 holds up to about 3.4e38
```

`docs/diagnostics.md:60` documents YEV1015 for any suffix type. `ROADMAP.md` (Phase
1 state) and `docs/reviews/phase-1-evidence.md:44` both say the value is checked
against the type's range. It is checked for integer types only.

### 2. The lowest value of every signed type cannot be written with a suffix

`compiler/src/lexer.rs:371-392` checks the literal's own value, which is still
unsigned at that point; the unary minus is applied later.

```console
$ printf 'print(-128#Int8);\n' > t.yev && yev run t.yev
error[YEV1015]: the value `128` does not fit in `Int8`, which holds -128 to 127
```

`-128` is a valid `Int8` (part 07 §7.1). No conformance case covers the boundary.
`integer_bounds` works around the same class of problem for `Int64` by writing
`-9223372036854775807 - 1`.

### 3. `Byte` is accepted as a numeric suffix type, but part 07 §7.1 does not call it numeric

`docs/spec/06-lexical-structure.md:37` requires the name to be "a numeric type from
part 07 §7.1". In §7.1, `Byte` sits in the "Raw data" row with `Bytes` and `Buffer`,
not in the integer rows.

`compiler/src/lexer.rs:570` accepts it and gives it the range 0 to 255, which no
document states. `docs/grammar.md:38` lists it as a `type-name`, and the conformance
case `literal_suffixes` uses `0b1010#Byte`.

Either §6.1 has to say that `Byte` is a numeric type for a suffix and give its range,
or the compiler has to reject it. Today the normative sentence and the compiler
disagree.

### 4. Part 06 §6.4 says float suffixes are not implemented, in the commit that implements them

`docs/spec/06-lexical-structure.md:104` still reads: implemented "Digits, `.`, digits;
`1.` is an error", required "The same, plus suffixes and the other literal forms".

`1.5#Float32` works (`compiler/src/lexer.rs:161`), and §6.1 line 34 uses it as the
example. The row is stale and understates the compiler. It is the one row of that
table the commit did not update while it updated the integer and string rows.

### 5. The evidence states a requirement the phase does not meet, and the acceptance criterion is rewritten rather than delivered

`docs/reviews/phase-1-evidence.md:17`: "Every rule in part 06 §6.1–§6.3 has at least
one positive and one negative case".

`docs/spec/conformance/README.md` gives `none` on at least one side for four of the
eleven rules: YEV-LEX-01 (line 18, both sides), YEV-LEX-03 (line 20, negative side),
YEV-LEX-08 (line 25, both sides), YEV-LEX-10 (line 27, both sides).

The same criterion is written into `ROADMAP.md` §Phase 1 Acceptance, and part 23
YEV-TEST-01 asks for a positive and a negative acceptance test for every feature.
The map's own header adds "or with the reason it has neither", which is a weaker
criterion than the one the phase accepted. The reasons given are honest and the
evidence row's third column admits the weaker check, but the requirement column
should not claim the stronger one.

### 6. The test that claims to catch one code used for two conditions cannot fail inside a file

`compiler/tests/diagnostics_doc.rs:77-96`: `message_after(text, code)` finds the first
occurrence of the code in the whole file and returns the first message after it. The
loop at lines 98-138 therefore compares every occurrence against the first one's
message, never against its own.

In a scratch copy I added a second
`Diagnostic::new(Phase::Lex, "YEV1003", "a completely different condition", …)` to
`compiler/src/lexer.rs`. All four `diagnostics_doc` tests still pass.

The evidence (line 21) and the file's header (lines 6-8) say the compiler "cannot use
one code for two conditions". It can, within a file, and the suite will not notice.

### 7. A float literal too large for a 64-bit float becomes `inf` silently, and the diagnostic documented for it cannot fire

`compiler/src/lexer.rs:153-160`: `text.parse::<f64>()` returns `Ok(inf)` for an
overflowing literal, so YEV1003 is never raised. A literal of 400 nines followed by
`.0` prints `inf` and exits 0.

`docs/diagnostics.md:50` documents YEV1003 as "A float literal outside the range of a
64-bit float". The documented condition is unreachable, and a program can hold a
value the language has no literal for, with no diagnostic.

### 8. Minor: the map's negative side for YEV-LEX-04 is a passing program

`docs/spec/conformance/README.md:21` names `text_keeps_whitespace`, which has a
`.out`, in the negative column. `compiler/tests/conformance_map.rs:98-121` checks
only that a named case exists with one expectation, so it cannot tell a positive case
from a negative one. The column means "a program that must be rejected", and this
cell is not one.

### 9. Minor: `UInt64` and `UInt128` are checked against `i64::MAX`

`compiler/src/lexer.rs:573-574`. The literal is held in 64 bits, so a value above
`i64::MAX` fails as YEV1004 before the suffix is read. The code comment at lines
557-560 records this, but part 06 §6.4 and the evidence do not, so a reader of the
specification would expect `UInt64` to accept its whole range.

### 10. Part 26 §26.2 is claimed as implemented and is not in the repository

`ROADMAP.md` §Phase 1 "Specification implemented" names part 26 §26.1, §26.2 and
§26.5. §26.1 and §26.5 are delivered in `docs/VERSION.md`. §26.2 is the table of
stability channels (Stable, Beta, Preview, Nightly) and what each promises. Nothing
in the repository states the channels or says which one this version is, and
`docs/VERSION.md` does not mention them. The evidence file has no row for part 26 at
all, so a reader of the evidence would not see the claim.

## Verdict

The harness is real and the counts are exact: 121 tests, 42 conformance cases, six
examples, green CI, nothing mocked, and the gaps the evidence admits are the gaps the
code has. Four of the defects above are the class this review exists to catch. A
normative sentence added in this commit (the value must fit the suffix type) is not
implemented for the float types and is reported as done; a test claimed to prevent
one code for two conditions cannot detect it; part 06's own table contradicts the
code it describes; and the phase's acceptance criterion is met by rewriting it in the
map rather than by meeting it.

Under the author's rule for every phase, complete, with no errors and no simulation,
and reviewed before the next one, this phase is not done yet.

FAIL
