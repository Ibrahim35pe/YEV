# The compiler's diagnostics, as a form

`yev types <file>` prints the diagnostics the compiler raises for a program, in a written form that
`compiler/tests/bootstrap_check.rs` holds. It is the target the checker written in YEV will be compared
against, the way `yev tokens` is the lexer's and `yev ast` is the parser's: the comparison is against a
form rather than against a second implementation.

`yev check <file>` reports the same diagnostics for a person to read. The two are two renderings of one
list, and the test holds them to each other: a diagnostic the report names and the form does not, or the
other way round, fails there rather than in a case.

## The form

One line a diagnostic, in the order the compiler found them:

    error 59455633303137 68..74

- `error` is the kind of line. A form with one kind of line is still a form: a line that began with
  anything else would be a fact this version does not write.
- the second word is the code, `YEV3017`, as its bytes in lowercase hex - the rule the token form, the
  tree form and the resolve form all use, for the reason they give: two escaping rules that disagree
  would make two different texts read the same.
- the third word is the span the diagnostic underlines, as two numbers with `..` between them.

A program the compiler accepts writes nothing and exits 0. A program it refuses writes one line per
diagnostic and exits 1, and the exit code is the one `yev check` answers with.

## What the corpus holds

Over the 548 cases of the corpus the compiler refuses 259 and accepts 289, and it raises 269
diagnostics over the 259: ten of the cases carry more than one. Those four numbers are pinned in the
test, and the test also holds that every line's code decodes to a `YEVnnnn` code, that every span is
inside its source, and that the codes and their order are the ones the human report names.

## The types the checker gave

A program the compiler accepts writes one line per expression the checker typed:

    type 23..32 496e743634

The span of the expression and its type as a text in lowercase hex, so `496e743634` is `Int64`. The
checker records the type of every arithmetic expression - it is the one table it answers with today,
and the interpreter enforces a fixed width from it - and the form writes those.

The map the checker keeps has no order of its own, so the order here is the source's: by the start of
the span, and then by its end, because two expressions can begin at the same offset. A form that wrote
the map's order would write a different file for the same program on a different day.

Over the corpus: 289 cases are accepted, 97 of them carry a type line, and the lines number 143 over
nine distinct types - `Int64` 111 times, `Float64` 12, `Int8` 6, `String` 5, `Int32` 4, `Int16` 2,
`Int128`, `Float16` and `Float32` once each. Those five numbers are pinned in the test.

## What the form does not carry yet

The type of every other expression, and the type of a binding: the checker computes them and does not
keep them, so there is nothing to write. A form that wrote what the checker does not keep would be a
form of the specification rather than of the compiler, and the comparison the bootstrap needs is
against what the compiler answers.
