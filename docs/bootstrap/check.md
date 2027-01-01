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

Over the 563 programs of the corpus the compiler refuses 259 and accepts 304, and it raises 269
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

Over the corpus: 290 cases are accepted, 102 of them carry a type line, and the lines number 151 over
nine distinct types - `Int64` 111 times, `Float64` 12, `Int8` 6, `String` 5, `Int32` 4, `Int16` 2,
`Int128`, `Float16` and `Float32` once each. Those five numbers are pinned in the test.

## What the checker in YEV claims first, and what it does not

The checker in YEV is held to the refusals a walk with names, scopes, signatures and the item table
can decide: 56 cases, named one by one in the test, 52 of them check-phase. The checker's own set is
220 refusals, so 168 are unclaimed, and the front end's refusals are separate again - 24 the lexer
and 16 the parser, which the lexer and the parser in YEV already answer.

The 174 are not a queue of one-line gaps, and reading them as one is how a week disappears. Grouped
by what blocks each:

- **The back end, 6 - and this group was wrong for an hour, which is worth keeping.** The float
  literal bounds - `Float16` and `Float32`, upper and negative, `float_suffix_does_not_fit`,
  `exponent_does_not_fit` - are claimed now, and they were never blocked by the back end: `>` and
  `<` on two `Float64` values were lowered and emitted all along. What refused them was `??` on
  `float_parse`, whose type the source does not write, and that refusal was not a property of the
  program: the same expression ran under `yev run` and did not build. The lowering types
  `float_parse` now, the way it already typed `read_bytes`, and the six cases followed. The mistake
  was reading a refusal's words as a statement about the language when they were a statement about
  one expression - the second time in a day, after the arithmetic rule that refused every pair of
  differing known types.
- **Inference, 11.** The rest of `YEV3016` - a list's element type, a construction's field types, a
  method's receiver, a function type, a tuple - needs the type of a value rather than the type of a
  name.
- **Context-dependence, 1.** `integer_too_large`: `let x: Int128 = 9223372036854775808;` is accepted,
  because the literal takes the type the declaration gives it, and refused only where nothing
  declares one.
- **Language features the walk does not carry, about 21.** Groups (`YEV3137`, 7 cases), a file
  crossing into a task or out of the scope that opened it (`YEV3095`, 6, and `YEV3096`, 4),
  deprecation (`YEV3152`, 4).
- **The tail, about 135.** Around 110 codes with one or two cases each - operators, keys, traits,
  comparisons, the ownership family - where each case is its own rule rather than a member of a
  family.

Two rules came out of this campaign and they outlive it. A refusal must be a property of the program,
not of what the walk happens to know: the arithmetic rule that refused every pair of differing known
types was wrong on `optional_narrowing.yev`, where the walk holds the declared `Int64?` because it
does not narrow, and `integer_too_large` is the same mistake in the other direction. And a guard
already in the tree can catch a change it was not written for: the no-false-positive test found that
rule, not the person writing it.

The numbers are held by the test - 56 claimed, 52 check-phase, 168 unclaimed of 220 - so that the 56
cannot later be read as the checker being done.

## The checker in YEV, as far as it goes

`bootstrap/checker/check.yev` answers sixteen of the twenty-two codes: a program that declares `main`
(`YEV3167`), a macro declared twice (`YEV3165`), an attribute written twice on one declaration
(`YEV3153`), an `import` in a file on its own (`YEV3125`), and a macro call naming a name no macro
declares (`YEV3160`), and a macro call that passes a number of arguments its macro does not take
(`YEV3161`), a declaration or a case that takes a builtin's name (`YEV3043`), a name read where no scope binds it
(`YEV3005`), and four ways of assigning to a name that is bound once (`YEV3010` for `let`, `YEV3011`
for a parameter, `YEV3012` for `const`, `YEV3093` for a name a closure captured as a copy), and a pattern that names a case the
program does not declare (`YEV3037`), and a literal that does not fit the type it names with its suffix
(`YEV3015`), and an attribute written where nothing reads it (`YEV2048`), and a value written where the place wants another type (`YEV3016`), for a declaration
and for the two sides of an arithmetic operator. Over the corpus that is forty-two cases,
named one by one in `compiler/tests/bootstrap_checker.rs`, and the test holds the checker to the form
on exactly those: the same codes, the same spans, the same order.

Two guards come with the list. A case that is not on it is not claimed, so the seventeen other cases
the list of forty names and the checker does not answer are outside this comparison and counted
elsewhere. And the checker raises nothing over the 293 cases the compiler accepts: a checker that
refuses a program the compiler takes is the one defect a list of refusals cannot show, so it is held
from the other side.

The two about a macro call are not about a declaration, and their spans go opposite ways. A call
naming a name no macro declares spans the name alone, because the name is the thing that is not a
macro. A call that passes the wrong number of arguments spans the whole call, from the name to the
closing parenthesis, because the name and the arguments are one expression and either side of the
mismatch alone would leave a reader looking at the other.

The spans the form writes are not all the declaration's. A name declared twice spans from where it was
first declared to where it is declared again, because the two declarations are the fact; an attribute
written twice spans the second attribute alone, from its `@` to the end of its argument when it has
one. Both were read off the form rather than chosen.

## The walk the checker carries

The checker walks every statement the way the resolver does: it opens a scope for each body, binds the
names the body declares, binds a function's parameters, a `for`'s variable, a match arm's pattern and a
lambda's parameters, and it reaches the bodies written inside a statement. It writes those scopes and names before
its diagnostics, in the resolver's own form - a scope line with the number the walk gave it and the span
it covers, then the names it binds - and `compiler/tests/bootstrap_checker.rs` compares them line for
line, in order, to the `scope` and `binding` lines of `yev resolve` over the 452 cases the resolver
answers: 1019 scopes, 844 bindings and 3544 reads, pinned. A read is compared with the scope it was
found in and the binding it resolved to, not with its name and span alone. A rule the walk misses is a
missing line there, and an order that differs is a different scope number at the same position, which
is what a name's visibility is read from.

`YEV3005` rests on it. The rule is not "the form says `binding none`": the form resolves in written
order and the compiler does not, so a read inside a function body of a name bound at the top of the
file below that body is recorded `none` and is defined. Defined, for this code, is: a binding in a
scope the form resolved it to, or a binding in the file's own scope when the read is inside a function,
or a case, a function, a type, a type parameter, a builtin or a standard library type the file names.

Two consequences are measured rather than assumed. The walk's own output is unchanged by this - the
`use` lines still carry the form's resolution, and the comparison above holds - because definedness is a
separate question from what the form records. And over the whole corpus the checker's answer equals the
form's on 306 of the 550 programs: the 291 the compiler accepts, these fifteen refusals, and one case
where the two name different defects in one program: an attribute written in front of an `import`,
where the compiler refuses the attribute and the checker refuses the import. Both are true of that
program and the form stops at its first, so it is an ordering difference and not a false refusal.

Three classes were fixed rather than named, each because the rule was wrong and not because a table was
missing. A name written where a type is written is resolved by the type checker, so a type the compiler
knows and has not implemented no longer gets a second refusal about its name. An attribute's name is
the name of an attribute and not a name a program reads. And a hint - `inline`, `noinline`, `tailrec` -
is a word of the language, whether or not a function follows it, which also means the declaration after
a stray hint is still a declaration.

`compiler/tests/bootstrap_checker.rs` holds that count as a test over the whole corpus: the cases where
the checker writes a diagnostic the form does not are named one by one, and a name that is not expected
fails. There are two, and both are two findings about one program rather than a false refusal: the
attribute before an import, and the attribute before a closing brace, where the parser refuses the
attribute and the checker refuses the `main` the same file declares. That is
the guard a list of claimed cases cannot be - a false refusal of a program the compiler accepts would
never appear on such a list.

The four assignment codes are one rule with the binding's kind deciding the code, and the kind is read
from the token written before the binding's name - `let`, `const`, `var`, or none of those for a
parameter, a pattern binding or a `for` variable - which keeps the walk's own lines unchanged. The name
an assignment writes is resolved the way a read is, outward through the enclosing scopes, and a name
bound outside an anonymous function is refused with `YEV3093` before its binding's kind is asked,
because the assignment is lost rather than refused for being written twice.

The walk is the resolver's, with the scopes and the reads taken out: the resolver threads a scope
number through its returns because its form carries one, and a checker that needs the names alone
carries none. What that costs is one thing the comparison cannot show - a rule both walks miss is a
line both are missing - so the cases it is held over are the resolver's, not a wider set.

The builtin names are the one table in the checker that the compiler also holds. A program in YEV
cannot call `builtin_arity` or `is_builtin_type_name`, so the checker carries the names itself, and a
copy that drifts would have it refusing a name the compiler accepts. The two lists are therefore
written in the checker in marked blocks a test can read, and `compiler/tests/bootstrap_checker.rs`
compares them to `builtin_function_names` and `builtin_type_names` name by name, both ways, with the
counts pinned at 42 and 24. A name added on one side and not the other fails the suite. What that
equality cannot see is a builtin the compiler gains without the list here gaining it; the Rust side
pins its own count so that is a change to a number, not a silent widening.

## The type table in YEV, as far as it goes

The checker reads the tree the parser writes - one line a node, its depth the spaces in front of it, and
the span it covers the last word - rather than parsing expressions a second time. That is the smaller of
the two routes and the one that keeps one grammar: `bootstrap/parser/parse.yev` is already held to Stage
0's trees by `compiler/tests/bootstrap_parser.rs`, and a second parser inside the checker would be a
second thing to keep right.

From the tree it writes the type of every arithmetic expression whose operands it can type: a literal's
own type, a typed literal's suffix, a name's from the binding the tree records for it - a `let`'s
declared type, a parameter's type, or the type of the expression the binding was given - and a
negation's from what it negates, unless what it negates is a bare literal: a bare negated literal takes
the type of the place it is written in, so `-3` is an `Int64` in an `Int64` place, and the form writes no
line for one. A literal that names its own type is not that: `-9223372036854775808#Int64` is an `Int64`
whatever the place, and the form writes its line. The comparison is against the `type` lines of
`yev types`, in order, over the 78 cases named one by one in `compiler/tests/bootstrap_checker.rs`: 118 of
the form's 143 lines. A call to a function the file
declares has that function's declared result type, which the tree carries on the item.

The other 19 cases carrying a type table are not claimed, and the reason is measured: the form's span for
an expression is the AST's, and this reads it from the tree, so a line that is missing is an operand the
tree does not type - an operand that is a call's result or a `??` fallback. No case carries a line the
form does not: `the_checkers_type_table_writes_no_line_the_form_does_not` holds every one of the 97 cases
with a table to that, which is a stronger thing than the list of claimed cases, and it is what caught
twenty-seven lines over twenty cases before a negated literal stopped being typed. One thing this does
not do: a call to a function outside the file - a builtin, or a method - has no type here, and a line
whose operand is one is not written.

## The memory a run has

The checker in YEV stops on `YEV5029`, "this run reached the end of the memory this back end gives it",
for none of the corpus's 548 cases. That was checked rather than assumed: at 8 MiB, 23 cases stop because
the lexer refused the file and there is no token form for the checker to read, and every other case runs
to the end - `compiler/tests/bootstrap_checker.rs` holds both halves of that, with the 23 named by their
absence of a form.

One case used to stop on a panic in the walk: `a_trailing_attribute_is_refused_inside_a_block` writes an
attribute before a block's closing brace, and the walk asked where a statement ends from a token that
begins none. An attribute inside a body is part of the declaration after it and not a statement of its
own, so the walk steps over it.

The ceiling is 8 MiB and it is now stated in one place: `native::ARENA`. The back end writes the `.bss`
block from that constant instead of from a number typed beside it, and `the_emitted_arena_is_the_constant`
in `compiler/src/native.rs` parses the number back out of the emitted directive and holds it to the
constant - watched failing by raising the constant and leaving a literal behind, which reads "the emitted
arena is 8388608 bytes and the constant is 33554432".

Raising it is not free, and the cost is measured rather than assumed: part 16 §16.5 records that a list
built one `push` at a time costs n²/2 × the entry's size against the arena, and `bootstrap_cost.rs` pins
the two numbers that measurement produced at this arena's size. A larger arena moves both numbers and the
paragraph with them. `.bss` is zero-filled and demand-paged, so a larger ceiling costs address space and
nothing physical until it is touched - which is why the ceiling can be raised at all - but the two
measured stops would have to be re-measured in the same patch.

## A richer table is a named follow-on, not a gap here

The form carries the types the checker answers with, and no more: the type of every other expression
and the type of a binding are computed and not kept, so there is nothing to write. A form that wrote
what the compiler does not answer would be a form of the specification rather than of the compiler, and
the comparison the bootstrap needs is against what the compiler answers.

A wider table is therefore its own item, with its own decision: after this phase closes, and after the
lowering and Stage 2's fixed point, which prove more about the compiler than a wider table would. The
reference implementation is the thing being matched, and it is not widened while the match against it
is being built - a target that moves while it is being hit is not a target.
