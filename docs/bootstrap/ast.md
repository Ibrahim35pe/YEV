# Stage 0's tree, written down

The third item of phase 13 is a parser written in YEV, and it is held to Stage 0's parser the way the
lexer is held to Stage 0's tokens: both sides write the same lines and a test compares them a line at
a time. This is the form Stage 0 writes, so that there is something exact to be held to.

## What the form gained, in order

The form grows by addition, and each addition belongs to a version of it. A comparison
across two of these is a deliberate act: a tree written before one of them has no line
for it, and a test that compares such a tree with one written after is comparing two
different forms rather than two readings of one.

1. A trait method's declared result: a `Result` line under every `Method` line, `type
   <written type>` or `type none`. Phase 13, patch 0171. A method that states no result
   says `none` rather than saying nothing.
2. A `where` clause's type arguments: `trait_args <a,b>` on the `Where` line, or
   `trait_args none`. Phase 13, patch 0172. The clause that names none says so.


## The form

One line a node, in source order, indented two spaces for each level of nesting:

```
<Kind>[ <fact>]... <start>..<end>
```

- `<Kind>` is the node's variant name, with its family where it has one: `Item::Fn`, `Stmt::Let`,
  `Expr::Binary`, `Pattern::Case`, `Attribute`, `Param`, `Arg`, `Case`, `Field`, `Method`, `Where`,
  `Result`, `Requires`, `Ensures`, `Then`, `Else`, `Arm`, `Guard`, `Entry`, `Position`.
- `<fact>` is the node's own data, in the order the table below gives, separated by one space. A
  node with no facts has none.
- `<start>..<end>` are byte offsets into the source, the start included and the end excluded, so
  `let` at the front of a file begins at 0.
- A node's span sits inside the span of the node that carries it. An item's span begins at its first
  attribute, because the attributes are part of what was written there.
- Every fact that is a text is written in lowercase hex, and a fact that is a list of texts writes
  each of them in hex, separated by commas. That is the rule `docs/bootstrap/tokens.md` gives, for
  its reason and for one more: two escaping rules that disagree would make two different texts read
  the same, and a second implementation has to be able to *produce* the fact, which the subset the
  compiler source may use cannot do for a text it has only as bytes. A hex payload is passed through
  without decoding it. So a name, a written type, a module, a callee and a hint are all hex.
- A number is written in decimal, and a float in the shortest form that reads back as the same
  value, so one number has one spelling.
- A boolean is `true` or `false`, and an absent optional is the word `none` in that fact's place,
  never a missing fact.

## The facts of each kind

| Kind | Facts, in order |
| --- | --- |
| `Item::Import` | `module <hex>`, `names <hex>,<hex>` when there are any, `alias <hex>` when there is one |
| `Item::Fn` | `name <hex>`, `public <bool>`, `async <bool>`, `types <hex>,<hex>` when generic, `hints <hex>,<hex>` when hinted |
| `Item::Struct` | `name`, `public <bool>` |
| `Item::Enum` | `name`, `public <bool>` |
| `Item::Extension` | `type <name>`, `public <bool>`, `module <name>`, `trait <name>` and `trait_args <a,b>` when it names one |
| `Item::Trait` | `name`, `public <bool>`, `sealed <bool>`, `types <a,b>` when generic |
| `Item::Macro` | `name`, `params <a,b>` |
| `Attribute` | `name`, then `text <hex>` or `argument <name>` when it carries one |
| `Where` | `parameter <name>`, `trait <name>`, `trait_args <a,b>` or `trait_args none` |
| `Param` | `name`, `type <written type>` or `type none` |
| `Result` | `type <written type>` or `type none` |
| `Method` | `name`, with a `Result` line under it carrying `type <written type>` or `type none` |
| `Case` | `name` |
| `Field` | `name`, `type <written type>` |
| `Stmt::Let` | `kind let\|var\|const`, `name`, `type <written type>` or `type none` |
| `Stmt::Assign` | `name` |
| `Stmt::For` | `item <name>` |
| `Stmt::Expr`, `Stmt::If`, `Stmt::While`, `Stmt::Return`, `Stmt::Loop`, `Stmt::Guard`, `Stmt::Defer`, `Stmt::Break`, `Stmt::Continue`, `Stmt::Match`, `Stmt::Block` | none |
| `Pattern::Case` | `name`, `bindings <a,b>` with `_` for a position the pattern does not bind |
| `Pattern::Binding` | `name` |
| `Pattern::Wildcard` | none |
| `Expr::Int`, `Expr::Float` | the value |
| `Expr::IntTyped`, `Expr::FloatTyped` | the value, then the type it was written with |
| `Expr::Str` | the bytes in hex |
| `Expr::Bool` | `true` or `false` |
| `Expr::Var`, `Expr::MacroParam` | `name` |
| `Expr::MacroCall` | `name` |
| `Expr::Field` | `name` |
| `Expr::Element` | the position, as a number |
| `Expr::Cast` | `fallible <bool>`, `target <written type>` |
| `Expr::Borrow` | `mutable <bool>` |
| `Expr::Unary` | the operator's source text |
| `Expr::Binary` | the operator's source text |
| `Expr::Call` | `callee <name>` |
| `Arg` | `name <name>` for a named argument, nothing for a positional one |
| `Expr::CallValue`, `Expr::Lambda`, `Expr::Index`, `Expr::Fallback`, `Expr::Try`, `Expr::None`, `Expr::List`, `Expr::Map`, `Expr::Tuple` | none |

A written type is the type as the source writes it: the borrow sigil where there is one, the name,
its arguments between angle brackets, the length after a semicolon, `?` for an optional, and
` -> <type>` for a function type. A tuple type writes its elements between parentheses, separated by
commas.

## What it covers, and what it does not

It covers every variant of every node the parser answers with, and the printer's `match` has no
catch-all: a node added to the syntax tree cannot be left out of this form without the compiler
refusing to build, which is what keeps the form from describing less than the parser does.

It does not say what a node means. There is no type on a node, no resolution of a name, and no
scope: those are the checker's and the resolver's answers, and each will get its own form when the
bootstrap reaches it. It is not a source form either: comments, whitespace and formatting are gone,
because the parser's answer does not carry them.

A case the parser refuses prints no form at all: it writes `error[YEV...]` to the error output and
exits 1. The YEV parser has to refuse the same case with the same code, so the refusals are counted
and pinned rather than skipped: 39 of the corpus's 545 cases, of which 23 are refused before the
parser sees them (`docs/bootstrap/tokens.md`) and 16 lex and are refused by the parser.

`compiler/tests/bootstrap_ast.rs` holds both ends of this: the spelling of a small program, pinned
line for line, and every node of every case in the corpus, where each node's span has to sit inside
the span of the node that carries it. A printer that wrote a child's span where its parent's belongs,
or dropped a level of nesting, fails there on the line that carries the difference.
