# Phase 8: the standard library core — accepted

Accepted head: `73f0e98ce59698c74e33d3d54689e3aff1338577`, tree
`ba7fe718adf55da872df2db9fc06b73d670f95a9`, committed 2026-12-25T18:17:00Z.

The acceptance was given on the record of that head: 231 tests across the suite,
337 conformance case programs, the evidence file
[`phase-7-complete-evidence.md`](phase-7-complete-evidence.md) at 80 rows, and
continuous integration green. The reviewer re-ran the full suite at that head
before giving it, which is what the acceptance rests on; this file records the
verdict and the numbers that were reported for it, and adds nothing to them.

## What was accepted

Part [20](../../docs/spec/20-standard-library.md) §20.1–§20.11 as the subset the
phase states:

- `text_length`, `text_slice` and `text_byte` with their refusals (`YEV4050`,
  `YEV4051`, `YEV4052`), which are the primitives the text library is written on;
- `yev.text`: `length`, `contains`, `startsWith`, `endsWith`, `trim`, `split`,
  `join`, `replace`;
- `yev.collections`: `count`, `contains`, `first`, `last`, `appended`, `sum`,
  `map`, `filter`, `any`, `all`, `fold`, `distinct`, `sorted`, `flatMap`, `zip`,
  `chunked`, `reduce`;
- `yev.math`;
- `yev.core`: `identity`, `Eq` and `Ord`, as 28 extensions covering every type
  with a width.

## Recorded rather than built

Two items were handed back for their own commits rather than folded into the phase:

1. A §10.4 sentence saying that `?T` and `Result` cases are not patterns yet, and
   that `??`, `==` and the wildcard are today's route to their values.
2. A type-rendering function, so a diagnostic stops printing a merged module name
   (`YEV3037` showed `parse::ParseError`).

The second was closed later, in the commit that made `YEV3037` name a case's enum
the way a program writes it.
