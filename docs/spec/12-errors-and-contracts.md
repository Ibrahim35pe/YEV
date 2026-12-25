# 12 — Errors, results, exceptions and contracts

**Status:** normative. **Merged from:** Draft §12, §12.1–§12.4; Mobile §4.4 (the
contract and verification engine).

## 12.1 Classifying errors

**YEV-ERR-01.** YEV MUST distinguish four kinds of failure: an expected,
recoverable error; the absence of an optional value; an unexpected programming
error; and a fatal operational failure.
**YEV-ERR-02.** Every failure MUST NOT be turned into a general exception or a
`null` value.

## 12.2 The error interface

```yev
enum Result<T, E> {
    Ok(T),
    Err(E),
}

enum Option<T> {
    Some(T),
    None,
}
```

These are the standard description of two fundamental types.

**YEV-ERR-03.** Public library interfaces MUST use `Result` for an expected error,
`Option` for absence, and `throws` for thrown errors where the exception-handling
pattern suits the flow better.
**YEV-ERR-04.** A function's signature MUST declare it if the function throws.

## 12.3 Functions with declared errors

```yev
fn openFile(path: Path) throws -> File

fn parseConfig(text: String) -> Result<Config, ParseError>

fn getUser(id: UserId) -> Option<User>
```

## 12.4 Contracts and assertions

- **Preconditions:** conditions that must hold before the function.
- **Postconditions:** properties of the result after execution.
- **Invariants:** conditions that stay true for the object's whole lifetime.
- **Assert and check:** internal checks that are not a substitute for validating
  untrusted input.
- **Panic:** the last path for a programming defect that cannot be recovered from;
  it MUST produce a diagnostic report.

**YEV-ERR-05.** `assert` MUST NOT be used to validate input that comes from a
network, a file or an external system. Such input is validated and returns a
`Result`.

## 12.5 The contract and verification engine

The mobile extension document asks for light contracts: entry and exit conditions,
invariants, value-range verification and state-transition safety. The
specification does not claim whole-program correctness. The feature starts with
limited verification of properties that can be proven and analysed statically, and
it reports clearly what it could not prove.

**YEV-ERR-06.** A verification tool MUST report the properties it could not prove.
It MUST NOT present an unproven property as verified.

## 12.6 The decision this part leaves open

The source document both states a decision ("`Result`/`Option` for errors, with
declared thrown errors") and lists the choice between exceptions and `Result` as a
decision still requiring final approval, proposing both with clear guidance for
expected errors. The two readings are compatible only if the rule is: `Result` for
expected errors, `throws` for exceptional flow, both available, neither replacing
the other. That reading is recorded in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md),
Q-02, for the author to confirm before release 1.0.

## 12.7 The implemented subset

The compiler reports one error per run, in four phases (`lex`, `parse`, `check`,
`runtime`), with the file, line, column, the offending source line and a caret under
the offending span.

`Result` and `Option` exist as types from Phase 2 on, with `ok`, `err`, `some`, `none`
and the fallback `??`, and a `?T` is never used as a `T` without a check or a fallback
(YEV-TYPE-05). `throws`, `try`, `catch`, preconditions, postconditions, invariants,
`assert`, `panic` and the verification engine of this part do not exist yet: they are
Phase 6.

There is no `null`. Absence is `none` of an optional type, which settles Q-03 in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md): a value of no type is not a value.

## 12.8 What Phase 6 builds

The bootstrap cannot carry exceptions, because it has no stack to unwind in a way a
program could observe, and Q-02 is still open. What it can carry is the part of this
part that does not need them, and it builds that in this order.

**A failure that stops the program reports where it stopped, and this is built.**
`panic(message: String)`
ends the run with a diagnostic report: the message, the position, and the call stack
innermost first, each frame naming the function and the line its call is written on. A
programming defect that cannot be recovered from is the one case YEV-ERR-05 allows a
panic for, and a report that does not say where the defect was found is not a report.

**`assert(condition: Bool, message: String)`** is built, and is a panic with a condition in front of
it: it stops the run the same way when the condition does not hold, and does nothing
when it does. YEV-ERR-05 forbids using an assert to validate input from a network, a
file or an external system, and no compiler can see where a value came from, so the
rule is carried where it can be: the section says it, the diagnostic says that this is
a programming defect, and the code that validates input returns a `Result` instead.

**`?` after a `Result`** is the propagation YEV-ERR-03 asks for, and it is built. In a function that
returns `Result<T, E>`, an expression of type `Result<U, E>` written `expr?` is the `U`
when it is `ok`, and when it is `err` the function returns that error at once. It is
the one form of propagation that needs no unwinding: the error travels as a value, and
the signature already says it may.

**`requires` and `ensures`** are built, and they are checked, never proven: a condition
written after a function's signature, checked when it is called and when it returns, and
reported as a panic naming the clause that did not hold (`YEV4047`, `YEV4048`). `result`
in an `ensures` clause is the value the function returns, and a function that returns
`Unit` has no `result` to constrain (`YEV3108`). YEV-ERR-06 forbids presenting an
unproven property as verified, so nothing here is called a proof: the phase that adds a
verifier adds the report of what it could not prove. An invariant waits for a type with a
lifetime, which this phase does not have.

**A contract is written on a function, not on a trait's method.** `requires` and
`ensures` follow the signature of a `fn` declaration; a clause inside a `trait`'s method
list is a parse error, because a trait declares what a method takes and returns and the
implementation is where a contract has a body to check against. The phase that gives a
trait method a body is where a trait-level contract would mean something.

**A loop whose condition is constant is not analysed.** `loop { ... }` is the form for a
loop that cannot fall through, and the return analysis counts it as leaving; a `while`
is counted as leaving only when nothing it can do leaves, which a constant condition
does not tell it. `while (true)` is therefore not treated as `loop`, and that is a
decision rather than an oversight: recognising one constant is not an analysis, and a
special case for `true` would suggest the compiler reasons about conditions it does not
reason about.

**What stays out.** `throws`, `try` and `catch` wait for Q-02: the source documents both
decide the question and list it as undecided, and a language that answers it before its
author does would be answering for him. The verification engine's static proofs wait for
the type engine's later phases. Both are named here so that the absence is a decision
rather than an omission.
