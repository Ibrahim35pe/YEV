# 10 — Control flow, pattern matching and iteration

**Status:** normative. **Merged from:** Draft §10, §10.1, §10.2.

## 10.1 The forms

The language includes `if` and `else` as a statement and as an expression, `match`
and `when` for matching, `for`, `while` and `loop` for repetition, `break` and
`continue` with an optional label, `guard` for early exit, `defer` for resource
cleanup, and `try` and `catch` for thrown errors.

## 10.2 Exhaustive matching

**YEV-FLOW-01.** The compiler MUST verify that a match covers every case of an
`enum` and of a closed type.
**YEV-FLOW-02.** Matching MUST support conditions, guards and value extraction.
**YEV-FLOW-03.** Unreachable branches MUST be rejected, and duplicate patterns MUST
produce a warning.

**How this compiler reads the three rules above.** A `match` arm is a `when`, a
pattern, an optional guard in parentheses and a block. Three consequences follow, and
each has a diagnostic and a conformance case:

- An arm whose guard may fail covers nothing: a case counts as covered only when an
  unguarded arm matches it (`YEV3039`).
- An arm that a wildcard, a binding, or an earlier unguarded arm for the same case
  has already covered can never run, and is rejected (`YEV3036`).
- The same case matched twice where a guard could tell the two arms apart is a
  duplicate pattern, and warns (`YEV3047`). The program is accepted and runs.

A bare name in a pattern is read against the matched type: when it is a case of that
enum it is the case, and any other name binds the value. That rule is what lets a
field-less case be written `when Red` without a second spelling for a binding.

## 10.3 Iteration and iterators

**YEV-FLOW-04.** Every iterable type MUST implement the `Iterable` and `Iterator`
protocols.
**YEV-FLOW-05.** The standard library MUST support lazy sequences and generators,
so that transformation chains do not create unnecessary intermediate collections.

## 10.4 The implemented subset

The bootstrap compiler implements `if`, `else if` and `else`, `while`, `loop`,
`break`, `continue`, blocks, `return`, and the `match` of §10.2 with guards,
destructuring, exhaustiveness checking, unreachable-arm rejection and the duplicate
pattern warning. `for (item in iterable)` walks a `List<T>` and a `Range`; a range is
walked one number at a time and is never built into a list, which is the part of
YEV-FLOW-05 that exists.

What does not exist, and is not claimed here: the `Iterable` and `Iterator`
protocols of YEV-FLOW-04, which need traits and therefore Phase 4; generators and
transformation chains, the rest of YEV-FLOW-05; and `guard` and `defer`, which are
Phase 4's. A `for` loop over anything but a list or a range is refused (`YEV3035`).
