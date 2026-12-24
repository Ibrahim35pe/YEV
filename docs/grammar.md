# The YEV grammar

This is the grammar the Phase 0 compiler implements. It is written in EBNF, where
`{ x }` means "zero or more of `x`", `[ x ]` means "optionally `x`", and `|`
separates alternatives.

The grammar is LL(1): every construct can be parsed with one token of lookahead.
The implementation in `compiler/src/parser.rs` is a recursive-descent parser with
one function per precedence level.

## Lexical grammar

```ebnf
program     = { item } EOF ;

(* trivia is skipped between every pair of tokens *)
whitespace  = " " | "\t" | "\r" | "\n" ;
line-comment  = "//" { any-character except "\n" } ;
block-comment = "/*" { any-character } "*/" ;
(* a line starting with "///", or a block starting with "/**", is a
   documentation comment: still a comment, so it changes no meaning *)

identifier  = id-start { id-continue } ;
id-start    = letter | "_" ;
id-continue = letter | digit | "_" ;
letter      = any Unicode letter ;
digit       = "0" … "9" ;

int-literal   = decimal-int | binary-int | octal-int | hex-int ;
decimal-int   = digit { [ sep ] digit } ;
binary-int    = "0b" bin-digit { [ sep ] bin-digit } ;
octal-int     = "0o" oct-digit { [ sep ] oct-digit } ;
hex-int       = "0x" hex-digit { [ sep ] hex-digit } ;
float-literal = digit { [ sep ] digit } [ "." digit { [ sep ] digit } ]
                [ ( "e" | "E" ) [ "+" | "-" ] digit { [ sep ] digit } ] ;
(* any int-literal or float-literal may end with a type suffix *)
type-suffix   = "#" type-name ;
type-name     = "Int8" | ... | "Int128" | "UInt8" | ... | "UInt128"
              | "Int" | "UInt"
              | "Float16" | "Float32" | "Float64" | "Decimal" ;
(* `Byte`, `Bytes` and `Buffer` are raw data in part 07, not numbers, so they are
   not literal types *)
sep           = "_" ;
bin-digit     = "0" | "1" ;
oct-digit     = bin-digit | "2" | … | "7" ;
hex-digit     = oct-digit | "8" | "9" | "a" | … | "f" | "A" | … | "F" ;

string-literal = '"' { string-char | escape } '"' ;
multiline-text = '"""' { any-character | escape } '"""' ;
escape         = "\\" ( "n" | "t" | "r" | "0" | "\\" | '"' ) ;
string-char    = any character except '"' and "\\" ;
```

Keywords are reserved words, not identifiers: `let`, `var`, `fn`, `return`,
`if`, `else`, `while`, `const`, `true`, `false`. Every other word in part 06 §6.2 is
reserved as well: the compiler does not implement those features yet, and
refusing the name now is what keeps a program that uses one from breaking when
the feature arrives.

An integer literal is held in 128 bits so that `-9223372036854775808` can be
written, but a literal above 9223372036854775807 with no minus sign in front of it
is refused: the language's integers are 64 bits. A float literal must fit in a
64-bit float, and a number written with an exponent is a float literal. `1.` is not a float literal: a float needs at least one digit
on both sides of the point. A `_` separator has to sit between two digits of the
literal's own base, and a literal that names a base has no fractional part.

## Syntactic grammar

```ebnf
program     = { item } EOF ;

item        = function | statement ;

function    = "fn" identifier "(" [ parameters ] ")" block ;
parameters  = identifier { "," identifier } ;

block       = "{" { statement } "}" ;

statement   = let-statement
            | assignment
            | if-statement
            | while-statement
            | return-statement
            | block
            | expression-statement ;

let-statement      = ( "let" | "var" | "const" ) identifier "=" expression ";" ;
(* `let` binds a name once; `var` allows assignment to it afterwards;
   `const` binds a name to a literal and never changes *)
assignment         = identifier "=" expression ";" ;
if-statement       = "if" "(" expression ")" block [ else-part ] ;
else-part          = "else" ( if-statement | block ) ;
while-statement    = "while" "(" expression ")" block ;
return-statement   = "return" [ expression ] ";" ;
expression-statement = expression ";" ;

expression  = or-expression ;

or-expression     = and-expression { "||" and-expression } ;
and-expression    = equality { "&&" equality } ;
equality          = comparison { ( "==" | "!=" ) comparison } ;
comparison        = additive { ( "<" | "<=" | ">" | ">=" ) additive } ;
additive          = multiplicative { ( "+" | "-" ) multiplicative } ;
multiplicative    = unary { ( "*" | "/" | "%" ) unary } ;
unary             = ( "-" | "!" ) unary | call ;
call              = primary { "(" [ arguments ] ")" } ;
arguments         = expression { "," expression } ;
primary           = int-literal
                  | float-literal
                  | string-literal
                  | "true"
                  | "false"
                  | identifier
                  | "(" expression ")" ;
```

Two rules are enforced by the parser rather than by the grammar:

- the target of an `assignment` must be a name, so `1 + 2 = 3;` is rejected;
- the callee of a `call` must be a name, so `(f)(1)` is rejected.

## Precedence

Operators are listed from the loosest binding to the tightest.

| Level | Operators | Associativity |
| --- | --- | --- |
| 1 | `\|\|` | left |
| 2 | `&&` | left |
| 3 | `==` `!=` | left |
| 4 | `<` `<=` `>` `>=` | left |
| 5 | `+` `-` | left |
| 6 | `*` `/` `%` | left |
| 7 | unary `-` `!` | right (prefix) |
| 8 | `f(...)` call | left |

Parentheses override precedence: `(1 + 2) * 3` is `9`, while `1 + 2 * 3` is `7`.

## What the grammar does not have yet

No `for`, no `break`, no `continue`, no `struct`, no arrays, no modules, no
`import`, no function types, no closures, no `try`, no pattern matching, no
generics, no annotations. Their absence is deliberate in Phase 0; see
[../ROADMAP.md](../ROADMAP.md).
