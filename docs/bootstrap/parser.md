# The parser in YEV, as far as it goes

The third item of phase 13 is a parser written in YEV. It is held to Stage 0 the way the lexer is:
both sides write the same lines and a test compares them a line at a time. The thing compared is
`docs/bootstrap/ast.md`, and the parser's input is the token form `docs/bootstrap/tokens.md` already
describes, so the chain is tokens then tree with each link held on its own.

## The reader

`bootstrap/parser/tokens.yev` is the first piece and only the first piece: it reads the token form and
writes it back, token for token. That is not the parser, and the file says so rather than leaving a
reader to wonder. What it proves is the thing every later piece would rest on and nothing would
check: that a program in the subset can read the form and keep every field of every line - the kind,
the payload where there is one, and the two numbers of the span.

`compiler/tests/bootstrap_parser.rs` holds it to Stage 0 over the corpus: for every case `yev tokens`
answers a stream for - 529 of the 552 programs - the stream is written where the reader reads, the reader runs,
and its output is compared with the stream byte for byte. A case that reads one field differently
fails with the line number and both versions of the line.

## What reading the form in the subset took, and what it says about the subset

The form is printable ASCII by construction: a kind is letters, a payload is hex digits or a decimal
or a type name, and a span is digits and `..`. That is what lets a program in the subset read it at
all. The subset has no way to build a text from a list of bytes, so a byte becomes a one-character
text by slicing a constant alphabet of the 95 printable characters, and every text in the reader is
built that way.

Two facts about the form and the subset came out of writing it:

- A kind that carries a payload carries it even when the payload is empty. An empty text literal is
  `Str` and two spaces, so the reader keeps "has a payload" as its own fact rather than inferring it
  from the payload's length. The first version inferred it and lost exactly those three cases.
- A struct is not returned from a function: the back end refuses a `Token` returned from one
  (`YEV5028`). The reader therefore appends into the list it is given and answers the list, which is
  a shape the back end compiles. Every later piece of the parser meets the same limit.

Three constructs the subset's table already lists - `int_text`, `text_slice` and `text_length` (with
`text_byte`, `float_text` and `read_bytes`) - could not be used in an expression that needed their
type, because the lowering did not know what they answer. `docs/bootstrap/subset.md` promised them
and the lowering could not type them; it can now, and the reader uses all of them.

## The item header

`bootstrap/parser/parse.yev` prints two answers, in order: the token stream it read, and then, after
a line `-- tree --`, the header of every function it reached. The first half is the reader's guard,
because a tree parsed from a stream that was read wrongly is a tree of the wrong program; the second
half is the parser's.

The header it reads is: the attributes in front of the item, the hints (`inline`, `tailrec`), `pub`,
`async`, the name, the parameters with a type each, and the result - each printed as the tree form
writes it, with the spans the form gives. The item's span begins at its first attribute or at its
`fn` and ends at the body's closing brace, which is found by counting braces rather than by parsing
the body: the header is this increment's work and the span is the span of everything the item was
written as.

A statement written at the top level is an item of the program that carries no header, so it is
stepped over - to its `;` at the depth it began at, or to the `}` that closes the block it opened -
and the functions written after it are still reached.

## The statements

After the header, the parser walks the body and prints one line for every statement it reaches, in
the form's own words and at the form's own depth: `Stmt::Let` with its kind, its name and its written
type or `none` - the type read the same way a parameter's is, `Stmt::Assign` with the name it assigns, `Stmt::For` with its item, and
`Stmt::Return`, `Stmt::Break`, `Stmt::Continue`, `Stmt::Expr`, `Stmt::Block`, `Stmt::If`,
`Stmt::While`, `Stmt::Loop`, `Stmt::Guard` and `Stmt::Defer` with their spans. The spans are the
form's: a `let`, an assignment, a `return`, a `break` and a `continue` end at their `;`, an `if` runs
to the end of its last branch, a loop to the end of its block, and an expression statement carries
the expression's own span and not the `;`.

The depth is the part that is easy to get wrong, and it is where the form's `Then` and `Else` lines
matter: a statement inside a `while`, a `for`, a `loop`, a `guard`, a `defer` or a bare block is one
level in, and a statement inside an `if`'s branches is two, because the form writes a `Then` or an
`Else` line between the branch and the statements in it. A `match` is a level of its own: the matched
value is one level in, each arm one more, and the arm's pattern, its guard and its body's statements
one level below the arm.

A statement written at the top level is walked at depth zero and ends where the next item begins: a
function written after one is not part of it, and reading on would take the function's body for the
statement's expression.

## The items

A `struct` and an `enum` are read, with the attributes written in front of them: the item's line
carries its name in hex, `public` for a `pub` in front of it, and a span that runs from its first
attribute, or its keyword, to the `}` that closes its body. Under it come the attributes, then the
fields of a struct or the cases of an enum, one level in. A field's line carries its name in hex and
its type in hex, and its span is its name's and not its type's; a case's line carries its name and a
span that runs to the `)` that closes its fields.

A struct's field and a case's field are read as a name and a written type, the same pair a
parameter's type goes through, and a case's fields are `Field` lines one level under the `Case`.

An `import` is read too: one line, `Item::Import module <hex>`, where the module is the dotted path
as one text - the form prints a text as its bytes in hex, so `domain.User` is the bytes of that
whole path and not a list of names - and the span runs from the `import` to its `;`.

A parameter's type, a function's result and a binding's written type are read as a written type
rather than as one name: `List<Int64>`, `Int64?`, `&File`, `Result<Int64,String>`, `Array<Int64, 3>`,
and a function type. One reader answers all three - `type_end` finds where the type stops, at the
`=`, the `,` or the `)` that follows it, and `type_hex_at` prints what is between - so a type is
read the same way wherever it is written.

The form prints a type as the text of it in hex, so the parser builds the hex of the type it read -
the bytes of each name and the bytes of the punctuation between them - and four rules of the form
are the ones a reader would not guess:

- A function type's parameters are written in angle brackets where the source writes parentheses:
  `(Int64) -> Int64` is `<Int64> -> Int64`, and a function that takes nothing writes no brackets at
  all, so `() -> Int64` is ` -> Int64`, with a space on each side of the arrow.
- An optional is written with its `?` at the end where the source writes it in front: `?Int64` is
  `Int64?`.
- An array's length is written after a semicolon that follows the angle brackets, because the length
  is a number and not a type: `Array<Int64, 3>` is `Array<Int64>;3`.
- The arguments of a type are joined with a comma and no space, so `Map<String, Int64>` is
  `Map<String,Int64>`.

A literal with its type written after it is an atom of its own: `Expr::IntTyped 128 Int8` and
`Expr::FloatTyped <value> Float16`. The token carries the value and the type name in one text, so
the two are split at the last space; the value of a float is then printed the way the form prints
one - the shortest decimal that reads back, never an exponent - so `3.4e38` is printed
`340000000000000000000000000000000000000.0` and not the way it was written.

A `trait` is read, with its methods: the trait's line carries its name in hex, `public`, `sealed`,
its type parameters as `types <hex,hex>` when it takes any, and a span from its first attribute, or
its keyword, to the closing `}`; under it come the
attributes, then each method. A trait's method is not a function item in the form - it is a
`Method` line with the method's name and span, then its `Param` lines one level further in, and the
form prints neither a result nor the body of a method written with one. A trait's parameter type is
printed as the text written and not in hex, which is the opposite of a function's parameter: that is
the form's rule for a trait.

An `extension` is read, with its methods: `Item::Extension type <hex> public <bool> module <hex>`,
with `trait <hex>` after it when the extension implements one - `extension Point: Show { .. }`, where
the colon is what carries the trait - and `trait_args <hex,hex>` after that when the trait takes type
arguments, as in `extension Numbers: Iterable<String>`. `module` prints as nothing here, which is why
the line has two spaces before its span.

A trait's method is read for its result even though the form prints none: `fn items(value: Self) ->
List<T>;` has a written type where the method's result is, and reading it is what finds the `;` that
ends the method. The form prints neither the result nor the body, so neither is printed here. A method of an extension is a function item one level in, so it gets the
same `Item::Fn` line, parameters, result and body as a function at the top of a program, one level
further in.

A function that takes type parameters carries them as `types <hex,hex>` before its span, and a
`where` clause after the result is one `Where` line per clause, carrying the parameter's name, the
trait's name - the name alone, not its arguments - and the trait's span. A contract is
`requires <expression>;` or `ensures <expression>;` written between the header and the body: the form
writes a `Requires` or `Ensures` line with the expression's span and the expression one level further
in, before the body's statements.

A `record` is read by the same code as a `struct`, because the form writes it as one: the keyword is
the only difference between them.

A `macro` is `macro name($a, $b) { <expression> }`: `Item::Macro name <hex> params <hex,hex>`, with
the parameters printed as the comma-separated list of hex names the form uses for a list of names,
and the body as one expression one level in. A `$name` inside that body is `Expr::MacroParam`, an
atom of its own: it is a value the form names, not a variable.

## The patterns

An arm is `when <pattern> [if (<expression>)] { <statements> }`, and the form writes it as an `Arm`
line whose span runs from the `when` to the `}` that closes the body, then the pattern, then the
guard, then the body's statements. The three pattern nodes are the form's: `Pattern::Case`, whose
name is printed in hex because a name is a text and the form's rule for a text is its bytes in
lowercase hex, and whose bindings are printed as text, with `_` for a field the arm does not use;
`Pattern::Binding`, a bare name that binds the whole value, printed as the text it is; and
`Pattern::Wildcard`, which is nothing but a span.

A case's span runs from its name to its closing `)`, a binding's and a wildcard's span is the name's,
and a guard's span is the guard expression's and not its parentheses' - the same rule as everywhere
else in the form.

## The expressions

A statement's expression is printed node by node, in the form's words and at the form's depth:
values (`Expr::Int`, `Float`, `Str`, `Bool`, `None`, `Var`), containers (`List`, `Tuple`, `Map` with
its `Entry` lines), `Expr::Unary`, `Expr::Binary`, `Expr::Call` with an `Arg` line per argument,
`Expr::Field`, `Expr::Index` - of a name, of a list literal or of a bracket, all the same node -
`Expr::Element` with its `Position` line, `Expr::Borrow`,
`Expr::Cast`, `Expr::Fallback`, `Expr::MacroCall`, `Expr::CallValue`, and `Expr::Lambda` with its `Param` and `Result`
lines and its body's statements one level in. A lambda's parameter and result are written types, read
the same way a function's are, and a lambda written without `->` writes `Result type none` with the
lambda's own span and not its body's: the absence of a result is a fact about the lambda. A lambda is
read as one node before any operator is looked for, and an argument that begins with one runs to the
brace that closes its body: a comma inside a result type such as `Result<File, String>` is part of the
lambda and not a separator between two arguments. The binary levels are the parser's own - `||`, `&&`, equality, comparison,
addition, multiplication - and each is split at its last operator at that level, which is what makes
the tree lean left the way Stage 0's does: `a * b % c` is `(a * b) % c`.

Two rules of the form are worth naming because a parser that gets them wrong prints a line that
looks right: a bracket is not part of an expression node's span (`(1 + 2) * 3` spans from the `1`),
and a `-` or `!` after an operator is a prefix and not a split (`a - -1` splits at the first `-`, and
so does `a ?? -1`). A float is printed the way the form prints one - the shortest decimal that reads
back, never an exponent - so a literal written `1e3` is printed `1000.0`.

Four more of the form's rules came out of this increment, and every one of them was found by a case
refusing a plausible guess:

- A `)` at the end of a value is a grouping bracket and not part of the node's span, but only when
  nothing in front of it names a call, an index or a macro: `(message ?? 0)` ends at the `0`,
  `addOne(2)` at its `)`, `nope!(1)` at its `)`, and `(1, 2)` at its own `)` because a tuple owns its
  brackets. A `[` is never a grouping bracket, so a list and an index both own theirs.
- A grouping bracket is not part of an expression's span at either end, and a value that continues
  after the group - `(nested.1).0` - is read from the last `.` at its own depth, which is what makes
  two positions in a row two nodes. A tuple's own bracket is part of its span even when the tuple is
  only the first half of a longer expression: `(1, 2) == (1, 2)` begins at its first `(`.
- An `Arg`'s span is its value's span, by the same rules, so a tuple argument keeps its brackets and
  a parenthesised single expression loses them.
- `??` is the loosest level, and it is an operator when the question is whether the `-` after it
  begins a value: `get(map, "a") ?? -1` is a fallback whose right side is `-1`. Without that, the
  `-` splits the fallback in two and leaves its right side empty.

A call through a value - `holder.f(3)`, `steps[0](5)`, `(5).doubled()` - is `Expr::CallValue`: the
callee one level in, which is the same `Field` or `Index` node it would be on its own, then the
arguments as `Arg` lines beside it. Its span and its callee's begin at the receiver and not at a
bracket around it, which is the same rule that governs every other node here.

A cast, a fallback, a position, a borrow and a macro call each have their own shape in the form: a
cast carries `fallible` and its target type in hex and reads tighter than every binary level, so
`a < b as T` is `a < (b as T)`; a position carries its number and a `Position` line with the
number's span; a borrow carries `mutable` and begins at its `&`; and a macro call prints its name as
text and its arguments as expressions with no `Arg` line over them.

`compiler/tests/bootstrap_parser.rs` holds both halves over the corpus: the stream the parser read
against the stream it was given, and the header, statement and expression lines against `yev ast`'s
lines for the same case, patterns and the item kinds it reads included. It covers every case Stage 0
answers - 513 of the 548 - and each of them matches everything under its header, not only the header.

Thirty-nine of the 552 programs are not measured at all: Stage 0 refuses them, so there is no stream or
no tree to compare against, and the comparison has nothing to say about them. The other 511 are all
covered - every one of them matches `yev ast` line for line.

Three of those cases were added after the grammar was done, to turn stated boundaries into watched
ones: a trait with two type parameters, a conversion to a type that takes arguments, and a call
through a parenthesised value. A fourth boundary - a case's field written without a name - could not
be watched, because the language has no such shape: Stage 0 refuses `Circle(Int64)` with `expected :`
and the field's type, so the parser's refusal of it is a guard against a program the language does not
have rather than a gap in the parser.

A cast's type is the one place in an expression where a `>` is a bracket and not an operator, so the
split at every binary level is looked for on both sides of it and not inside it: `xs as List<Int64>`
would otherwise split at the `<` of its own type.

Two guards hold the comparison itself. One is that every case the parser does not answer stops at a
boundary visible in Stage 0's tree; the other, added after a line filter silently dropped the `Where`,
`Requires` and `Ensures` lines and shifted every case holding one, is that every family of line the
parser writes is a family the comparison collects. The second reads the parser's own source for the
lines it prints and fails by name when one of them is not in the list, which is what a filter that
drops a line should cost instead of a case failing on a line that was right.

A case that stops is not skipped silently, and the guard for that is still in the test: it requires
that every case the parser does not answer stops at a boundary it can see in Stage 0's tree, and that
every boundary it names is one the parser actually stops on. Nothing exercises that guard now - there
is no uncovered case left to explain - so it is a rule waiting for the first case that fails rather
than a rule that has been run. It was run for the last four increments, and it is what caught the
reason that was wrong for twenty-four cases.

The reason that read "a statement written inside an expression" for twenty-five cases was wrong for
twenty-four of them. It was given to any statement whose parent node was not a `Stmt::`, a `Then` or
an `Else`, and a method's statement sits under an `Item::Fn`: a generic method and a generic trait
were both being explained as a statement inside an expression. The reason now needs the parent to be
an `Expr::`, a generic function is read off an `Item::Fn` line at any depth, and a generic trait off
the `types` fact on its own line. Twenty-four cases moved onto the reason they actually stop at, and
two of those stopped on shapes the parser could not read - a generic trait and an index on a list
literal - which this increment then read.

The reasons are counted over the cases the parser does not cover, so they are the shape of what is
left rather than a count of constructs: one case stops at the first boundary in its tree, and a case
that holds two of them is counted once.

The corpus covers one `match` and it is a wildcard arm, so the corpus alone would let a guard, a
binding and a case with fields go unread and unwatched: a second test in the same file holds those
three programs to the form's own lines for them, and it is the evidence for the rest of the pattern
grammar rather than the corpus.

A `match` whose matched value is a map stops the parser, and says so: a map reads as the arms' block,
and which one the program meant is a question for the parser being replaced.

## What is not built

Nothing of the grammar the corpus holds. Every case Stage 0 answers is read, and the pieces this
document walked through are the whole of it: the item header, the statements, the items, the patterns
and the expressions.

What that does not mean: a shape the corpus does not carry is not read, and the parser says so when it
meets one. A case with a positional field, `Circle(Int64)`; a trait with two type parameters; a cast to
a type that takes arguments; a call through a parenthesised function value - each stops with a message
that names what it could not read. Those are stated boundaries rather than watched ones, and the
increment that reads one of them will bring the case that watches it.
