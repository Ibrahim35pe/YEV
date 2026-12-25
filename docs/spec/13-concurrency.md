# 13 — Concurrency, tasks and streams

**Status:** normative. **Merged from:** Draft §13, §13.1–§13.3.

Concurrency MUST be part of the language, not just a set of raw threads. The
proposed design combines structured concurrency, `async`/`await`, actors and
channels, and makes cancelling, awaiting and surfacing the errors of a task part
of its lifecycle.

## 13.1 The fundamental structures

| Structure | Meaning | The YEV rule |
| --- | --- | --- |
| `async` / `await` | Asynchronous execution that can be suspended and resumed. | MUST NOT block the interface thread; every `await` is a declared suspension point. |
| `Task` | A unit of execution with an owner and a scope. | MUST be inside a parent scope; there are no orphan tasks by default. |
| `TaskGroup` | A group of related tasks. | The parent awaits the results and cancels the rest according to policy when one fails. |
| `Actor` | Isolated state reached by messages. | Every modification passes through the isolation boundary. |
| `Channel` | A typed send and receive channel. | Supports bounded capacity, back pressure and closing. |
| `Stream` | An asynchronous flow of values. | Supports cancellation, back pressure and error handling. |
| `Mutex` / `Atomic` | Low-level synchronisation tools. | Require careful use and documented concurrency level. |

## 13.2 Safety principles

**YEV-CONC-01.** A type that crosses a task boundary MUST be `Sendable` or MUST
transfer its ownership.
**YEV-CONC-02.** Actor isolation MUST protect mutable state.
**YEV-CONC-03.** Cancellation MUST be cooperative, and long operations MUST
provide checkpoints.
**YEV-CONC-04.** Sharing mutable state without an `Actor`, a `Lock` or a
documented `Atomic` MUST be prevented.
**YEV-CONC-05.** Diagnostic tools MUST show the task tree, parent relationships
and dependencies.

## 13.3 The standard concurrency interfaces

```yev
fn loadData() async throws -> Data
fn spawn<T>(operation: async () -> T) -> Task<T>
fn sleep(for duration: Duration) async throws -> Unit
fn withTimeout<T>(duration: Duration, operation: async () -> T) async throws -> T
fn channel<T>(capacity: Int = 0) -> Channel<T>
```

## 13.4 The implemented subset

The bootstrap compiler has no suspension and no parallelism: a program is one thread of
execution and a call stack of at most 200 frames. `async`, `await` and `actor` are reserved words, so a
program that names something with one of them is refused where it is written (`YEV1010`)
rather than at a call that quietly ran in order.

This phase fixes the meaning before it writes the code, so no construct arrives with a
semantics that a later phase has to change:

- One thread and one queue. A spawned task goes on a queue that the program's own run drains,
  a task runs until it suspends, and the order is the queue's. A program therefore behaves the
  same on every machine until a parallel executor is a thing this part states and builds; a
  scheduler that ran tasks in an order the machine chose would make every program a test of
  its own timing.
- `await` is the only suspension point, and a function that suspends says `async` in its
  signature. Nothing suspends where the program did not write it, so a function that does not
  say `async` runs to completion when it is called.
- Cancellation is cooperative. A task is asked to stop and stops at its next checkpoint, which
  is an `await` or an explicit checkpoint, and a task group does not answer while a child of
  it still runs.
- `Sendable` is checked where a value crosses a task boundary: a type that holds a reference or
  a resource is refused there rather than shared between two tasks.
- The task tree is what a diagnostic names. Every task has a parent, and a report about a
  stopped run names the tasks in progress with their parents, the way a panic names the calls
  that led to it (part 12 §12.8).

The first piece of it is built: the queue. `spawn(f: () -> Unit) -> Task` puts a call of `f`
on the queue and answers the task; `join(task: Task)` runs the queue, in the order the tasks
were spawned, until that task has finished; and a run drains what is left of the queue before
it ends, so every spawned task runs once — unless a task ends the run, because a panic or a
failed assertion in a task stops the program where it stands and the tasks behind it never
run. A task cannot wait for itself (`YEV4055`),
and a `Task` is a handle with no equality and no place as a `Map` key, because the queue it
names changes under it. `spawn` and `join` are builtin functions rather than keywords, so
`spawn` left the reserved list of part 06 §6.2 when it gained a meaning.

`cancel(task)` is the first piece of the cancellation rule: a task that has not started is
skipped when the queue reaches it, and the program carries on. A task that is already running
cannot be stopped, because a task runs to its end until there is a suspension point, so the
checkpoint a running task would stop at arrives with suspension rather than being promised
now.

**How suspension will be built.** The interpreter walks the syntax tree with a recursive
evaluator, so a frame cannot be paused where it stands. Two routes were considered and are
rejected for this increment: rewriting the evaluator as continuation-passing, which changes
every expression and every call for one construct, and one OS thread per task with a
hand-off, which would give the phase a parallelism it has not stated and an order the machine
decides.

What this phase will build instead is a subset that is real suspension and keeps the queue's
order. A task's body runs from the queue one statement at a time, with the task's own scope
held beside it, and `await(t)` written as a statement in a task body means: if `t` has not
finished, put the statements after this one back on the queue and let the queue carry on. A
task's state is then the statements it has left and its scope, which the queue holds already,
so nothing is copied out of a frame. Two limits follow from the subset and are refusals rather
than surprises: `await` outside a task body's statement is refused when it runs, and a task
body written as a closure is refused when it is spawned, because a closure's body is not a
statement list the queue can resume. When the evaluator becomes resumable, `await` widens to
expressions inside an `async fn` without changing what it means where it already works.

What is not built is suspension: a task's body runs to its end when the queue reaches it, so
`await`, `async`, cancellation and `Sendable` are still rules without code, and `async`,
`await`, `actor` and `task` are still reserved words (`YEV1010`). The queue is what they will
be built on, and it is real rather than a task that runs where it was spawned.
