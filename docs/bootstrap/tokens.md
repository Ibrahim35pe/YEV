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

## The lexer in YEV, as far as it goes

`bootstrap/lexer/scan.yev` writes this form itself, token by token, and
`compiler/tests/bootstrap_lexer.rs` holds its output to `yev tokens`' output for the same case, line
for line - the comparison's unit is a token, so the test has no opinion about how a line is spelled.

What the scan writes today is the whole of this form: keywords, identifiers, the operators and the
punctuation, `Str` for a text literal in either of the two forms the language has, the four kinds a
number takes with the value they carry, and `Eof`. That is every case in the corpus that Stage 0
lexes - 522 of the 545, the other twenty-three being the ones Stage 0 refuses - and the 522 are
named in `compiler/tests/bootstrap_lexer.rs` rather than counted, so a case that appears or
disappears is named too.

A number's value is its digits', so `007` is `7`, and the digits are carried as decimal digits
because the subset has no `Int128` in a signature and a literal can hold the whole of that width. A
float's value is the nearest `Float64` to its decimal, which is `float_parse`'s answer, and the text
that carries it is `float_text`'s. A base named by a prefix, a separator between two digits, a point
with a digit after it, an exponent with its own sign and a suffix after a `#` are all Stage 0's
rules, and a number after a `.` is a position and takes no fraction.

The scan stops where Stage 0 refuses, and every stop it makes is a panic, which is `YEV4043`: a `$`
with no name after it, an unknown escape, a text literal that is never closed, a suffix that names no
numeric type, and a value outside the range the type holds. Stage 0's own codes for the same
conditions are `YEV1024` for the `$`, `YEV1005` for the escape, `YEV1006` and `YEV1018` for the
unterminated literals, and `YEV1003` for a value it cannot represent; the scan reports `YEV4043`
because it does not make Stage 0's refusal - it stops.

## What holds it

`compiler/tests/bootstrap_tokens.rs` runs `yev tokens` over every case in `tests/conformance/cases`
and holds five things: the count of cases is the pinned 545, and the count the lexer refuses is the
pinned 23; every stream ends with `Eof`; every span stays inside the source and never starts before
the token before it; every identifier's hex payload is exactly the bytes its span names; and this
record names the two counts it is held to, so a corpus that grew says so here instead of leaving the
number to drift.

The two counts are pinned and not floored: a case that appears or disappears without the number
moving is a change to what the bootstrap is held to, and the test says so instead of passing.
