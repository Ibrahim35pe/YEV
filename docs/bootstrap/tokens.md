# Stage 0's tokens, written down

The second item of phase 13 is a lexer written in YEV, and it is held to Stage 0's tokens one at a
time over the corpus. That comparison needs something exact to be held to, and a stream of Rust
values is not it. `yev tokens <file>` writes the stream in a form another program can produce, and
the YEV lexer will produce the same form, so the comparison is a line against a line.

## The form

One line a token:

```
<kind>[ <payload>] <start>..<end>
```

- `<kind>` is the variant's name: `Let`, `Ident`, `LParen`, `Eof`.
- `<payload>` is written only for the kinds that carry one, after a space: `Int 42`,
  `IntTyped 42 i32`, `Float 3.5`, `FloatTyped 3.5 f32`, `Str 6869`, `Ident 746f74616c`,
  `MacroParam 78`.
- A number is written in decimal, and a float in the shortest form that reads back as the same
  value.
- A text payload is the bytes of the text in lowercase hex. Not quoted and escaped: two escaping
  rules that disagree would make two different texts read the same, and hex has no rules to
  disagree about. A program comparing streams does not need to read the text, only to tell it apart.
- The separator is one space and not a tab, because the lexer written in YEV writes its numbers
  with `print`, which separates values with one space, and the subset has no conversion from a
  number to text. A hex payload holds no space, so the last space on the line is the one before
  the span.
- `<start>..<end>` are byte offsets into the source, the start included and the end excluded, so
  `let` at the front of a file is `Let 0..3`.
- The last line is always `Eof`, whose span is where the source stops.

A case the lexer refuses prints no stream at all: it writes `error[YEV...]` to the error output and
exits 1. The YEV lexer has to refuse the same case with the same code, which is why the refusals are
counted and pinned rather than skipped.

## What holds it

`compiler/tests/bootstrap_tokens.rs` runs `yev tokens` over every case in `tests/conformance/cases`
and holds four things: the count of cases is the pinned 544 and the count the lexer refuses is the
pinned 23; every stream ends with `Eof`; every span stays inside the source and never starts before
the token before it; and every identifier's hex payload is exactly the bytes its span names. The last
one is the one that would catch a span drifting away from the token it belongs to - it was watched
failing by writing every start one byte late, and it named the case and the line for each of them.

The two counts are pinned and not floored: a case that appears or disappears without the number
moving is a change to what the bootstrap is held to, and the test says so instead of passing.
