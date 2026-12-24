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

**YEV-FN-02.** An optimisation hint MUST NOT change a program's meaning. A program
with and without `inline` or `tailrec` MUST behave identically.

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
bound once (`YEV3011`), a return statement, recursion, calls before declaration,
and a call-depth limit of 200 frames reported as a runtime error. It does not implement function values,
closures, named or default arguments, overloading, generators, generics or
effects.

The distance to this part is closed by Phases 2 and 4 in
[../ROADMAP.md](../../ROADMAP.md).
