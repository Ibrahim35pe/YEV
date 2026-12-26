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

What the module path reaches today, said once here rather than claimed paragraph by paragraph: the
interpreter stops on `panic`, on an `assert` that does not hold, and on a `requires` or an `ensures`
clause that does not hold. Two of those four reach a module: `panic` and the stop an `assert` reaches
are lowered into YIR's `panic` instruction, and a module that reaches one stops with the interpreter's
report under `YEV5027`. A `requires` or an `ensures` clause does not reach a module, and the lowering
refuses both with `YEV5016`, because YIR carries no instruction for a check at the call and at the
return. `?` on a `Result` is the interpreter's too, and the lowering refuses it earlier still, because
`Result` is not a type a module carries. Each paragraph below therefore says which path it describes,
and the increment that lowers one of them moves that paragraph with it.

**A failure that stops the program reports where it stopped.** `panic(message: String)` ends the run
with a report: the message, and the calls in progress innermost first, each naming the function that
was called and the line its call is written on. A call through a value is a call in progress like any
other, and its frame is named the way the program named what it called: the function's own name when
the value holds a function the program declared, and `an anonymous function` when it holds a body the
lift made, because the name the lift gave that body is not a name the program has (part 08 §8.5). A panic at the top level of a file has no call in
progress, so its report is the message and the position the diagnostic already carries, and it does
not invent a frame for a function nothing called. A programming defect that cannot be recovered from
is the one case YEV-ERR-05 allows a panic for, and a report that does not say where the defect was
found is not a report.

Both layers stop with that report, and neither builds it on its own. The lowering hands the run a
fault that carries the code, the sentence the program built, and the calls in progress as frames: a
function and the line its call is written on, innermost first. One renderer turns those frames into
the text, the same function the interpreter's own stop calls, so a back end that emits native code
calls that renderer rather than writing the parentheses a second time. That is also why a module is
given the program's text: without it the frames name the calls and not the lines, which is a module
built without a source rather than a language that reports less. A statement after the one that stops
cannot run, so the checker does not treat it as a way to reach the function's end and the module
lowers nothing for it: the two paths stop at the same statement, instead of one of them refusing a
program the other runs.

**`assert(condition: Bool, message: String)`** is a panic with a condition in front of it: it stops
the run the same way when the condition does not hold, and does nothing when it does. Like `panic` it
is built in the interpreter and lowered into the same instruction, so a module that reaches the stop
reports it under `YEV5027` with the interpreter's sentence. YEV-ERR-05 forbids using an assert to validate input from a network, a
file or an external system, and no compiler can see where a value came from, so the
rule is carried where it can be: the section says it, the diagnostic says that this is
a programming defect, and the code that validates input returns a `Result` instead.

**`?` after a `Result`** is the propagation YEV-ERR-03 asks for, and it is built in the interpreter. In
a function that
returns `Result<T, E>`, an expression of type `Result<U, E>` written `expr?` is the `U`
when it is `ok`, and when it is `err` the function returns that error at once. It is
the one form of propagation that needs no unwinding: the error travels as a value, and
the signature already says it may.

**A contract violation is a stop, and that answer is provisional.** A `requires` or an `ensures`
that does not hold stops the run, and nothing in the program can observe it: there is no `catch` in
this build, and `throws` waits for Q-02. The answer is provisional because the two clauses may part
company when Q-02 is answered: a precondition that fails is the caller's mistake, and it could become
an error the caller receives, while a postcondition that fails is the callee's and stays a stop. The
cost is worth writing down with it: a `requires` on a function other people call is a landmine for
the caller while the language targets programs a person runs, and it becomes a real problem when the
language targets a server, where a caller has no way to answer a stop. Neither sentence is a rule
yet, and repeating them does not make them one.

**`requires` and `ensures`** are built in the interpreter, and they are checked, never proven: a condition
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
