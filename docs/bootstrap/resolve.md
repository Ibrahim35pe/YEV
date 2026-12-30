# The resolve pass's answer, as a form

The third piece of the front end is the resolver: the pass that decides what every name in a program
means before anything runs. Stage 0's pass is `compiler/src/resolver.rs`, and it already answers more
than a yes or a no - it returns a record of the scopes it opened, the names each one binds, every place
a name is read and the binding it resolved to, and the items the file declares. That record is what a
language server reads to answer "where is this declared", so it is the compiler's own resolution
rather than a second opinion about it.

`yev resolve <file>` prints that record in a written form, and `compiler/tests/bootstrap_resolve.rs`
holds it. This is the resolver's target in the same way `yev ast` is the parser's: the comparison is
against a form, not against a second implementation of the pass, so the resolver written in YEV has
something to be held to before it exists.

## The form

One line a fact. A name is a text, and a text is its bytes in lowercase hex - the rule the token form
and the tree form both use, for the reason both give: two escaping rules that disagree would make two
different texts read the same. A span is two byte offsets with `..` between them.

    scope <index> <start>..<end>
      binding <name> <start>..<end>
    use <name> <start>..<end> scope <index> binding <index|none>
    item <name> <start>..<end> public <bool>

The scopes come first, in the order the pass opened them, each followed by the names it binds at one
level in. Then every place a name is read, in source order, each naming the scope it was found in and
the binding it resolved to. Then the items the file declares.

A use's binding is `none` when the name is a function, a builtin or a case: those are resolved, but no
scope binds them, and a form that said `0` for them would be saying they are the first local.

`none` is not the same as undefined, and there is a fourth class the corpus measures: a name bound by a
statement at the top of the file written AFTER the function body that reads it. The pass resolves a
read against the bindings that begin at or before it, so that read names no binding, while the compiler
resolves the name - a function body is not read in the order it is written, and a top-level `let` below
it still binds it. Twenty-nine reads over twenty-one cases are that class, and the compiler refuses
none of them at the read's span. `compiler/tests/bootstrap_resolver.rs` holds both halves: the count,
and that no diagnostic lands on those spans.

Nothing is indented by what it belongs to beyond a scope's own bindings, and a use names its scope by
index rather than by position: a reader that had to count indentation to know what a line meant would
be a reader that could get it wrong.

## What the test holds

Over the corpus `yev resolve` answers 451 of the 548 cases - the rest are the ones Stage 0 refuses
before the pass runs. Over those it prints 1017 scopes, 842 bindings, 3533 uses and 341 items, and
those numbers are pinned: a form that stopped carrying one of them, or carried more than the pass
found, moves them.

Two things the test checks rather than pins, because they are what makes the form readable as an
answer at all: every use names a scope that exists, and every use that names a binding names one that
scope holds.

A name a pattern binds is a binding like any other: the arm's scope binds it, the form carries a
`binding` line for it, and a use of it resolves to that binding. A bare name that is a case binds
nothing - `when On` matches the case `On` - and the record says so by having no binding line for it.
The pattern carries one span for all of its names, so a name destructured out of a case's fields is
recorded at the pattern's span rather than at its own, which is the one place the form is coarser than
the source.

A binding's declaration lies inside the range of the scope that records it, and that is checked. An
earlier version of this section said it was not, and gave a reason: that a parameter is bound by a
scope whose range is the body, so its declaration comes before the range begins. That reason was wrong
about the record - a function's scope covers the whole declaration, parameters included - and it was
covering a defect. The record kept every scope it opened and never closed one, and it appended a name
to the last scope it had opened rather than to the one the name was bound in: a `let` written after a
block or a lambda was recorded against that block, at an offset outside the block's own range. 154
bindings over the corpus were recorded in a scope that does not contain them.

## The resolver in YEV, as far as it goes

`bootstrap/resolver/resolve.yev` answers the whole form: the file's own scope, the scope each function's
body opens with the parameters it binds, the scopes inside them, the items it declares, and every read
with the scope it was found in and the binding it resolved to. Its reader is the parser's,
unchanged - the resolver is handed the same token form the parser is, and reading it is the same
problem - and what it adds is a walk over the top-level tokens that prints the scopes and then one
`item` line for every function, struct, enum, trait and record.

`compiler/tests/bootstrap_resolver.rs` holds it to the form over the corpus. The item lines are
compared for every case `yev resolve` answers - 451 of the 548 - and they are 341 lines, the same 339
the form's own test pins. The scopes and the names they bind are compared for all 451 of those cases, named in the test, and they are 842 binding lines - the same number the form's own test pins.

The scopes are held by a list of names rather than by a count, because a count moves with the work and
cannot tell a wrong scope from a shape the resolver does not write yet: both make it smaller in the
same direction. A name on the list means the resolver wrote exactly the scopes Stage 0 wrote for that
case, in order, and a case joins the list only when that has been watched. The list holds all 451 of
the cases the pass answers, so the scopes section is the resolver's whole answer rather than a part of
it. The reads need no list: every case the pass answers is compared on them, so a case that stops
agreeing stops the suite, and the count is what says none was skipped.

A case whose scope line is missing is a defect and not a line the comparison skips: the resolver writes
one line for the file's scope, and a version of it with that line removed reports every case as "wrote
0 lines for the file's scope where the form has one".

Two rules the corpus taught, and both are about what an item is rather than where it is written:

- A `fn` that does not begin a statement is a lambda. `let f = fn () { .. }` declares no item, and a
  scan that emitted one would be answering a question the form does not ask.
- `pub`, `sealed`, `async` and the attribute in front of an item are not the item's own token: the
  keyword still begins the statement after them, which is why `sealed trait Shape` is one item and not
  none.

The file's scope is `Span::new(span_of(first).start, span_of(last).end)` over the file's items, and
that one line took four rules to get right, each of which cost a round of the corpus:

- An attribute and a bare hint in front of an item are not in the item's span: `@deprecated("..")` and
  `inline` are written before the keyword, and the item begins at its keyword. A walk that began the
  range at the `@` started 26 bytes early on the first case that had one.
- A `macro` or an `import` is an item the record gives no span, so either of them at an end of the
  file makes that end zero. The range is not a repair of the record; it is the record.
- An item is a statement here, and a statement written at the top level is an item: `let input =
  open(..)` and a bare `{ .. }` block both reach the file's range, and both end where the parser's
  `statement_end` says a statement ends.
- A block written at the top of a file begins at its `{`, which is read before the depth a brace
  raises: a walk that counted the brace first began the range inside the block.

`statement_end` is written out in the resolver as well as in the parser. A file in this language does
not yet reach a function in another file, so the rule is stated twice; it is one rule, and the parser's
own `let`, assignment and expression-statement branches call the one copy they can.

Two rules about a function's scope, both of them from the pass rather than from the form:

- The scope covers the whole declaration, from the `fn` to the `}` that closes the body, and the
  parameters are bound in the order they are written. A `;` in the header - the one after a `requires`
  or an `ensures` clause - is not the end of the item, which cost 47 bytes on the first contract case.
- A generic list in angle brackets comes before the parameter list, and a comma inside one is not a
  parameter: the token kinds for the two brackets are `Lt` and `Gt`.

The scopes inside a function are written - a block, a branch, a `while`, a `loop`, a `for`, a `match`
arm, a `guard`, a `defer` and a lambda - and so are the names each binds and the statements at the top
of a file, which the pass walks before any function. Every case the pass answers is compared on those,
and on the items: an `extension`, a `macro` and an `import` declare no item line in the form, so their
absence is not a gap.

The reads are written by name and span for every one of the 451 cases the pass answers, 3517 reads,
and there is no list of the cases that agree: every case the pass answers is compared, so a case that
stops agreeing stops the suite.
A read is a name in value position or a name a written type mentions. A function's header is read - its
parameters' types and its result type, before any statement, which is why they come first in the form -
while a method's header is not, and neither is a lambda's. An item's declaration is read before any
statement: the type an `extension` names and the type of each field a `struct`, a `record` or an `enum`
declares. Every function's header is read before any item's field types, wherever the items are
written: a struct written above a function still has its fields read after that function's header, and
a struct whose field is a function type reads the same `Int64` twice, so the order shows in the spans
and not in the names.

What a construct declares or names is not a read, and four constructs are stepped over as regions
rather than read name by name: a `where` clause's trait name and the type arguments it takes; the names
written inside a `requires` or an `ensures` clause; the type a conversion names, so `300 as UInt8`
reads nothing and neither does `300 as? UInt8`, which is the same conversion with a question mark and
its own token kind; and a macro call, whose name and arguments are replaced where they are written. A case's
name where an `enum` declares it is not a read either, the way a type parameter is not, and neither is
`mut` in a borrow, which is part of the type written. A type parameter in `<..>` is a name the item declares, not one it reads, and `requires` and
`ensures` are words of the language written as identifiers. The name a
statement assigns to is written rather than read, and a lambda's body is stepped over where it is
written so its reads are recorded once, in its own scope. A statement is also walked once and not
twice: an identifier in value position ends the statement's start, so `total = total + 1` is read from
its own first token and not again from its `=`, which is what a walk that let an identifier stand as
the beginning of a statement did.

What a read resolves to is written on the same line: the scope the name was found in and the position
of the binding within that scope, or the file's scope with no binding when nothing binds it. The rule is
the pass's: the scopes whose span contains the read are taken innermost first - the smaller span first,
and where two scopes share a span the smaller number, which is the outer one - and in each of them the
first binding of that name which begins at or before the read is the answer, so a binding written after
the read does not resolve it. A name no enclosing scope binds is written against the file's scope with
no binding, which is where the search ended. Which of two bindings of one name in one scope wins is not
decided by the corpus, which has no such case: the pass takes the first and this record does not claim
more.
