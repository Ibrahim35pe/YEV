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

## 10.3 Iteration and iterators

**YEV-FLOW-04.** Every iterable type MUST implement the `Iterable` and `Iterator`
protocols.
**YEV-FLOW-05.** The standard library MUST support lazy sequences and generators,
so that transformation chains do not create unnecessary intermediate collections.

## 10.4 The implemented subset

The bootstrap compiler implements `if` and `else if` and `else`, `while`, blocks
and `return`. It has no `for`, no `break`, no `continue`, no `match`, no `guard`
and no `defer`. Pattern matching is Phase 3 and the remaining control forms follow
it in [../ROADMAP.md](../../ROADMAP.md).
