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
number takes with the value they carry, and `Eof` - over the sources it can read, which the two
paragraphs below on whitespace and identifiers bound. That is every case in the corpus that Stage 0
lexes - 527 of the 550 programs, the other twenty-three being the ones Stage 0 refuses - and the 527 are
named in `compiler/tests/bootstrap_lexer.rs` rather than counted, so a case that appears or
disappears is named too.

What separates two tokens is the whole of Unicode's White_Space set, not four ASCII bytes: U+0009 to
U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F and
U+3000, which is what Rust's `char::is_whitespace()` answers for. The scan reads bytes and decodes
the codepoint to decide it, so a source separated by a form feed, a vertical tab or a no-break space
lexes the way Stage 0 lexes it. `whitespace_and_the_bom_are_the_ones_stage_zero_has` walks every
codepoint Rust calls whitespace, every control below U+0020, DEL and U+FEFF, and requires both sides
to lex the same stream or both to refuse.

An identifier is a run of codepoints, decoded the same way, so a non-ASCII name is one token and not
a run of bytes. Whether a codepoint is a letter is Unicode's answer and not an approximation: the
scan carries two range tables, Alphabetic and Numeric, and asks them by binary search.
`tools/unicode/gen.py` writes those tables out of Unicode's own data - `UnicodeData.txt` and
`PropList.txt`, version 18.0.0 of the Unicode Character Database, both checked in beside it under
`tools/unicode/` - so the table is reproduced without a network by `python3 tools/unicode/gen.py`,
and `python3 tools/unicode/gen.py --check` fails if the block in the scan and the data disagree. The
two files are byte for byte what unicode.org serves at `/Public/UCD/latest/ucd/`, checked against a
fresh download on 2026-12-28, and their SHA-256 sums are in the repository beside them
(`0736451d...9ea08950` for `UnicodeData.txt`, `f438f532...a1d955d6` for `PropList.txt`), so a reader
checks the copy rather than trusting it.
Alphabetic is the letter categories plus `Other_Alphabetic`, which is what Rust's
`char::is_alphabetic()` answers; Numeric is Nd, Nl and No, which is what `is_alphanumeric()` adds.
`the_scan_unicode_table_is_rusts_alphabetic_property` holds the first, last and middle codepoint of
every range, and the codepoint on each side of it, to those predicates, and
`every_codepoint_is_the_one_unicode_calls_alphabetic`, which the long-sweeps job runs, holds every
codepoint in the space to them.

So a non-ASCII letter is a name - `let été = 1;` and `مرحبا = 1;` lex the same on both sides - and a
non-ASCII punctuation mark is not: `let € = 1;` is `YEV1008` in Stage 0 and a stop in the scan, which
is what row 13B of `ROADMAP.md` asked for and what this closes.

The three places a run of identifier characters is read after something that is not an identifier - a
literal's suffix after `#`, a base literal's digits, and a macro's parameter after `$` - decode the
codepoint too, so a separator ends the run there as it does anywhere else; reading a byte at those
three sites took the bytes of U+00A0 for identifier characters and made `42#Int8\u{a0}` a stop where
Stage 0 writes `IntTyped 42 Int8`.

A number's value is its digits', so `007` is `7`, and the digits are carried as decimal digits
because the subset has no `Int128` in a signature and a literal can hold the whole of that width. A
float's value is the nearest `Float64` to its decimal, which is `float_parse`'s answer, and the text
that carries it is `float_text`'s. A base named by a prefix, a separator between two digits, a point
with a digit after it, an exponent with its own sign and a suffix after a `#` are all Stage 0's
rules, and the scan keeps them rather than approximating them: a separator that does not sit between
two digits of the base, a base prefix with no digit after it, a base literal with a point or with
letters after its digits, a point with no digit after it, an exponent with no digit and a value past
`Int128` are all stops. A number after a `.` is a position and takes no fraction; its exponent is
still an exponent, which Stage 0 keeps and the scan keeps with it.

A suffix is written after `#` and nowhere else, and the name it writes is Stage 0's name and not the
spelling in the source: `42#Int` writes `IntTyped 42 Int64`, because `Int` and `UInt` are spellings
whose names are `Int64` and `UInt64`. A letter run right after a number with no `#` is the next
token, so `42abc` is `Int 42` and `Ident 616263`.

The scan stops on the classes Stage 0 refuses that it can meet, and each stop is a panic, which is
`YEV4043`. The first of them is checked before the first token is written: a file that is not valid
UTF-8 is Stage 0's `YEV1009` wherever the bad byte sits - inside a text literal or a comment as much
as between two tokens - so the scan checks the whole file and a file with one bad byte writes
nothing. A file is not valid UTF-8 when a byte is a lone continuation byte, when a lead byte has no
continuation or the wrong one, when a three- or four-byte lead's second byte is below the lowest it
may be - `e0 81 af` and `f0 81 81 81` are overlong encodings of a codepoint that has a shorter one -
when the sequence is a surrogate, or when it is above U+10FFFF.
`a_source_that_is_not_valid_utf8_is_refused_wherever_the_byte_sits` holds it with six kinds of bad
bytes in a text literal, a multi-line literal, a line comment, a block comment and an identifier, and
with a valid multi-byte sequence in each of those places still lexing the same way on both sides. The classes it stops on are: a `$` with no
name after it; an unknown escape; a text
literal that is never closed; an unterminated block comment; a `#` with no name after it; a suffix
that names no numeric type; a suffix that names the other kind, `1.5#Int8` or `1#Float16`, which
Stage 0 refuses as `YEV1022` and `YEV1017`; a word reserved for a part of the language that does not
exist yet, which Stage 0 refuses as `YEV1010`; a byte this language has no token for; a digit
separator that does not sit between two digits; a base prefix with no digit after it; a base literal
with a point or with letters after its digits; a point with no digit after it, whether the number
had a fraction already or not, so `1.` and `1.5.` are both stops and `1.5.5` and `1.5e3.` both lex,
and a digit there is a decimal digit, so `1.b`, `1.e5` and `1.false` are stops where a hexadecimal
digit would have made them fractions; an exponent with no digit; and a value past `Int128`.

That is a list of classes and not the whole of Stage 0's refusals, and the one it leaves out is
named rather than implied: a suffix whose value is outside its own type's width is lexed by both and
checked later, so `300#Int8` and `99999999999999999999#Int64` are written the way Stage 0 writes them
and refused, if at all, after the lexer.

Two lists decide which words are which, and they are not the same list. The keyword table above is
held to the words the compiler implements, `token.rs`'s `keyword` match. The words reserved for
later are `lexer.rs`'s `RESERVED_FOR_LATER`, which the harness reads and requires the scan to stop
on - except a word that is also an implemented keyword, `const` being the one that is both, which is
written as the keyword it is.

Stage 0's own codes for the same conditions are `YEV1024` for the `$`, `YEV1005` for the escape,
`YEV1006` and `YEV1018` for the unterminated literals, `YEV1001` for the unterminated block comment,
`YEV1010` for a reserved word and `YEV1003` for a value it cannot represent; the scan reports
`YEV4043` because it does not make Stage 0's refusal - it stops.

## What holds it

`compiler/tests/bootstrap_tokens.rs` runs `yev tokens` over every case in `tests/conformance/cases`
and holds five things: the count of programs is the pinned 550, and the count the lexer refuses is the
pinned 23; every stream ends with `Eof`; every span stays inside the source and never starts before
the token before it; every identifier's hex payload is exactly the bytes its span names; and this
record names the two counts it is held to, so a corpus that grew says so here instead of leaving the
number to drift.

The two counts are pinned and not floored: a case that appears or disappears without the number
moving is a change to what the bootstrap is held to, and the test says so instead of passing.

## What the stream's shape is held by

The item this slice belongs to says the scan streams with a fixed lookahead of two and keeps no token
list. Those are two claims, and different things hold them.

A number after a `.` is a position, and whether the token before it is a `.` is the whole of what
decides that: every token clears the flag and the `.` sets it. A branch that left it standing made
`1.5` after a `.` and a word a position and a whole number, which is what the generated test below
found.

`compiler/tests/bootstrap_lexer.rs`'s `a_token_is_written_before_the_bytes_after_it_are_read` cuts
nine cases at every one of their 259 token boundaries - the nine include `numeric_conversion.yev`,
whose `as?` is the one token decided by the byte after a word - and requires the cut's stream to be
exactly the whole case's tokens that end at or before the cut, followed by the `Eof` that says where
the cut is. That holds "no token is decided by bytes after it": a token whose bytes needed a byte
past its own end writes a line the whole case does not have, or writes it late.

The comparison was a prefix until it was measured, and a prefix cannot tell "wrote them all" from
"dropped the last one": a stream built as the whole case's tokens up to the cut minus the last, then
the `Eof`, passed all 244 boundaries the eight cases had. It is an equality now.

It does not hold "no token list", and this record says so rather than letting the check's name imply
otherwise: a scan that read the whole source before writing anything would write the same stream at
every cut, because a truncated file is simply the whole file for that run. What holds collection-first
is the bare-`$` input, and that one is watched failing: with the scan made to write the `MacroParam`
for a `$` that has no name after it before it stops, the harness fails on the stream it wrote,
`MacroParam  8..9`, where Stage 0 writes nothing at all because it has collected its tokens first.

For the `as?` peek the check is a guard, and that was watched: the reviewer mutated the rule that
makes `as?` one token and the check failed at cut 117 of `numeric_conversion.yev`. The measurement is
the reviewer's; this record's author watched the criterion fail for a held-back writer instead, and
not the check saying so.

For the held-back writer the check is a check. That failure mode was watched at cut 189 of
`two_positions_in_a_row.yev`, where the held-back scan writes nothing where the whole case has
`Ident 6e6573746564 145..151` - but the whole-case comparison went red at the same time, so what was
watched is the criterion being false for that writer, not the check saying so. A mutation that
isolates the cut would hold every token's line until the next one is decided, and the numbers and
strings are printed inside `scan_number` and `scan_string`, which return the end position to the
loop; that mutation is a restructure of the program rather than a mutation of it.

The lines the corpus cannot reach - a letter run right after a number, an exponent after a position,
`Int` and `UInt` as spellings, a separator in the wrong place, a value past `Int128` - are held by
`a_line_the_corpus_does_not_reach_is_lexed_the_same_way`: 19 lines Stage 0 lexes, which the
scan must write the same stream for, and 38 it refuses, which the scan must stop on, plus
every word of `lexer.rs`'s `RESERVED_FOR_LATER` read at run time.

`a_generated_source_lexes_the_same_way_on_both_sides` builds 240 sources from a pool of the shapes a
lexer branches on - keywords, identifiers in two scripts, the four kinds of number, a typed literal,
a macro's parameter, `as?`, both kinds of text literal, both kinds of comment and the operators -
joined by separators drawn from the whole White_Space set, with a fixed seed so the run is the same
every time, seed `0x2545f4914f6cdd1d`. Each source is held to `yev tokens` the same way: the same
stream, or a refusal on both sides. One seed is what the build runs, which is deterministic and blind
to the seeds it does not run; the reviewer ran the same generator at ten seeds over 1,500 sources, and
that sweep found the trailing `.` above where the single seed had not. It is there because a class that only a reader of this record could think of is a class the
next reader will find: it found the flag above on its first run, and the three sites that read a byte
where a codepoint arrives are held by it as well as by the whitespace test.
