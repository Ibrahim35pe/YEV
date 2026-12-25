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
