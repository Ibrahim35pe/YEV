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

## What the form does not carry yet

What the compiler inferred: the type of an expression, the type of a binding, and the type a call
resolves to. The checker's answer to a program it accepts is that table, and it is the next part of
this form - `yev types` writes nothing for an accepted program because it has nothing to say about one
yet, and a form that wrote `ok` would be saying the file is fine rather than saying what it is.
