# 08 — Functions, procedures and expressions

**Status:** normative. **Merged from:** Draft §8, §8.1–§8.4.

## 8.1 Declaring functions

Every function has a name, parameters, and a declared or inferred return type. The
language supports named parameters, default values, calls in declared order,
generic functions, local functions, anonymous functions and closures.

```yev
fn calculateTotal(price: Decimal, taxRate: Decimal = 0) -> Decimal

fn greet(name: String) -> String

fn loadProfile(id: UserId) async throws -> Profile
```

**YEV-FN-01.** A function that returns a value MUST declare or infer its return
type. A public function's signature MUST be fully written out.

**YEV-FN-02.** A parameter is bound once by the call and MUST NOT be assigned to
in the function body. A function that needs to change a parameter declares a
`var` of its own.

The reasoning, since the source documents do not settle it: YEV has one rule for
names, that a name does not change unless it was declared `var` (YEV-LEX-11), and
a parameter has no place to write `var`. Making parameters mutable would be a
silent exception to that rule in the one place a reader is least likely to look
for one. The cost is a two-line preamble in the rare function that rewrites its
arguments, and the diagnostic names that fix (`YEV3011`).

## 8.2 Properties of functions

- **Overloading:** several functions may share a name if their signatures differ
  without ambiguity.
- **Named arguments:** parameters may be passed by name, for clarity in long
  argument lists.
- **Default arguments:** constant or safe defaults that do not run hidden side
  effects.
- **Variadic parameters:** several parameters of the same type, with clear rules
  on passing.
- **Closures and lambdas:** closures retain values under the ownership rules.
- **Extension functions:** behaviour added to a type without modifying its
  original definition.
- **Pure functions:** an optional marker that enforces the absence of observable
  side effects.
- **Inline, noinline and tailrec:** optimisation hints that do not change the
  program's meaning.
- **Generator functions:** functions that produce successive values through
  `yield` within an `Iterator` or `Stream`.

**YEV-FN-05.** An optimisation hint MUST NOT change a program's meaning. A program
with and without `inline` or `tailrec` MUST behave identically, and a hint is written
only before a `fn` declaration.

## 8.3 The call operator and return types

**YEV-FN-03.** A function MUST return `Unit`, a single value, a tuple, or a
`Result`/`Option`. The language MUST NOT use ambiguous multiple outputs; a tuple
or a `record` type is the preferred mechanism.

## 8.4 Expressions and operators

YEV supports arithmetic, logical, comparison, bitwise and assignment operations,
null-coalescing, safe navigation, ranges, an optional pipeline operator, string
interpolation, spread, destructuring, and operator overloading.

**YEV-FN-04.** Operator overloading MUST be constrained so that it cannot
misleadingly change the meaning of a fundamental operator. Defining `+` for a type
MUST NOT produce a result that is unrelated to addition's ordinary meaning.

## 8.5 The implemented subset, and the distance to this part

The bootstrap compiler implements functions with a fixed number of parameters
bound once (`YEV3011`), a return statement, recursion, calls before declaration, a
call-depth limit of 200 frames reported as a runtime error, function values and function
types (`(A, B) -> R`, with a function named by the program as the value, stored, passed,
returned and called through whatever holds it), generic functions with `where` clauses
(part 07 §7.4), `extension` methods (part 09 §9.1), anonymous functions written, typed and
checked, with a capture that is a copy, lowered into a function of the module where they are written
(part 16 §16.2), and overloading told apart by how many arguments a call passes
(§8.4). It does not implement named or default arguments, variadic parameters, operator
overloading, generator functions with `yield`, the purity marker or effects.

### Closures and lambdas: the rule this bootstrap can carry

An anonymous function is a `fn` declaration without a name, written where a value is
wanted: `fn (x: Int64) -> Int64 { return x + 1; }`. Its type is the function type of its
signature, `(Int64) -> Int64`, so it is stored, passed and called exactly as a named
function is.

A name the body reads from outside the anonymous function is captured as a **copy**,
taken once, where the anonymous function is written. That is the bootstrap's rule and it is what
makes a write to a captured name a refusal: `YEV3093` is a property of capturing a copy rather than a
rule of the language, so it is retired if a later phase lets a closure share state with the scope it
was written in. It is also what this bootstrap can
state honestly: there is no borrow, so there is nothing to capture by reference, and a
capture that must see a later change is the phase that builds ownership. The copy is
fixed at the moment the value is written, so an assignment to the original after that
point does not change what the anonymous function sees, and a captured name cannot be
assigned to inside the body, because it is a copy and the assignment would be lost. A
function value is still not comparable and not printable (`YEV3057`).

The two programs a reader writes to find out which of the two a capture is are answered here, and
both are measured: `var n = 1; let f = fn () -> Int64 { return n; }; n = 5; print(f(), n);` prints
`1 5`, so the copy is the one taken where the anonymous function was written and a later assignment
to the original does not reach it; and a lambda that assigns a name it captured is refused where it
assigns, with `YEV3093`, because the assignment would be lost. What follows from the two together is
what a lambda written in a loop means: every turn of the loop writes a new lambda, and each captures
that turn's values, so `var total = 0; for (i in range(0, 3)) { let f = fn () -> Int64 { return i; };
total = total + f(); } print(total);` prints `3` rather than `6`.

A name written on an argument is a field name in a construction, `Point(x: 3)`, and
nothing at all in a call: the bootstrap binds a call's arguments by position and has no
parameter names to fill, so a named argument at a call is refused (`YEV3098`) rather than
accepted and ignored. An argument that reads as though it chose a parameter and did not
would be the worst of the two outcomes, so it is not available.

`inline`, `noinline` and `tailrec` are written before a `fn` and are hints about cost:
the compiler accepts them, records them, and the program means the same with them and
without them. `compiler/tests/hints.rs` is what holds that: it runs one program with each
hint and once without, and fails if the output differs. A hint that cannot be honoured
costs nothing to accept, which is why accepting it is honest; a hint that changed what the
program did would not be a hint. The optimiser acts on none of the three today: a hint is
recorded and read by no pass, so a reader who writes `noinline` should not assume the
function stays out of the inliner. What the inliner does choose on is shape - a function
of one block, small, and answering without a stop - which is why a case that needs a body
kept out of it gives the body a second block.

The distance to this part is closed by Phases 2 and 4 in
[../ROADMAP.md](../../ROADMAP.md).
