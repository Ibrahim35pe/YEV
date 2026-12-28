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
answers a stream for - 522 of the 545 - the stream is written where the reader reads, the reader runs,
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

`compiler/tests/bootstrap_parser.rs` holds both halves over the corpus: the stream the parser read
against the stream it was given, and the header lines against `yev ast`'s header lines for the same
case. It covers 365 of the 545 cases, and the ones it does not cover are not skipped silently: the
test requires that each of them stops at something it can see in Stage 0's tree - an item that is not
a function (a `struct`, `enum`, `trait`, `extension`, `macro` or `import`), a type that is not a plain
name, a `where` clause, a contract, or a generic function. A case its grammar covers that it stops on
is a defect and the test says so.

## What is not built

The rest of the grammar: statements and expressions inside a body, the items that are not functions,
patterns, and the types that are not a plain name. Each is the next piece, compared the same way:
against the form, over the cases it covers, with the uncovered ones named.
