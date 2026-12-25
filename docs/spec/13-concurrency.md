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

The bootstrap compiler has no parallelism: a program is one thread of execution and a call
stack of at most 200 frames, and tasks are queued and resumed on that one thread. `async` and
`actor` are reserved words, so a program that names something with one of them is refused where
it is written (`YEV1010`) rather than at a call that quietly ran in order; `await` is a builtin
function, because the subset built here gives it a meaning.

This phase fixes the meaning before it writes the code, so no construct arrives with a
semantics that a later phase has to change:

- One thread and one queue. A spawned task goes on a queue that the program's own run drains,
  a task runs until it suspends, and the order is the queue's. A program therefore behaves the
  same on every machine until a parallel executor is a thing this part states and builds; a
  scheduler that ran tasks in an order the machine chose would make every program a test of
  its own timing.
- `await` is the only suspension point. Nothing suspends where the program did not write it,
  so a call that is not a task body's own `await` runs to completion when it is made. The
  subset has no `async` on a signature: what suspends is a task body, and a task body is the
  statement list `spawn` was handed, not a function's return type.
- Cancellation is cooperative. A task is asked to stop and stops at its next checkpoint, which
  is an `await` or an explicit checkpoint, and a task group does not answer while a child of
  it still runs.
- `Sendable` is checked where a value crosses a task boundary: a type that holds a reference or
  a resource is refused there rather than shared between two tasks.
- The task tree is what a diagnostic names. Every task has a parent, and a report about a
  stopped run names the tasks in progress with their parents, the way a panic names the calls
  that led to it (part 12 §12.8).

The shapes in §13.3 are the target shape, not the built one: `spawn<T>(operation: async () -> T)
-> Task<T>`, `sleep`, `withTimeout` and `channel` are what this part is aiming at, and §13.4
states exactly which of them exist today and what the rest will have to keep.

### 13.4.1 The queue

`spawn(f: () -> Unit) -> Task` puts a call of `f` on the queue and answers the task;
`join(task: Task)` runs the queue, in the order the tasks were spawned, until that task has
finished; and a run drains what is left of the queue before it ends, so every spawned task runs
once. A task cannot wait for itself (`YEV4055`), and a `Task` is a handle with no equality and
no place as a `Map` key, because the queue it names changes under it. `spawn`, `join`, `cancel`
and `await` are builtin functions rather than keywords, so `spawn` left the reserved list of
part 06 §6.2 when it gained a meaning.

The queue hands a task control, and the task keeps it until an `await`. Nothing preempts a
task, no statement counter decides whose turn it is, and a task that never awaits runs to its
end before the next task on the queue starts. "One statement at a time" names the state the
queue holds between suspensions, not a quantum the queue takes back: a task that is not waiting
is not interrupted, and the order two tasks print in is the order they were spawned.

A task body is a function value: a function declared with `fn`, or a closure, whose captured
names become the task's own scope. A closure that takes parameters is refused (`YEV4053`),
because a task body is called with nothing.

### 13.4.2 Suspension

`await(t: Task)` is the only suspension point. If `t` has finished, the statement after the
`await` runs at once. If it has not, the task goes back on the queue behind the tasks already
there, with its remaining statements, its index into them, its scope and the blocks it
deferred, and the queue carries on. That is real suspension: the task's state is kept and
resumed, and nothing about the order depends on the machine. The queue is therefore first in,
first out, and a suspended task goes to its tail, so the order after a suspension is fixed by
the program.

The state a suspended task keeps is five things: the statements left in its body, the index of
the one that runs next, the scope it has bound, the blocks its own scope deferred, and the task
that spawned it. The last one is what a diagnostic uses to name the task tree, which
YEV-CONC-05 asks for: a run that cannot finish names the tasks left and the task each was
spawned by.

Because the state is a statement list and an index, a task suspends only between the top-level
statements of its own body. `await` is refused anywhere else, each with its own code:

| Where `await` is written | Code | Why it cannot suspend there |
| --- | --- | --- |
| outside a task body | `YEV4058` | the program's own statements are not a task, so there is no queue to wait in |
| inside a bigger statement: a block, an `if`/`else` arm, `while`, `loop`, `for`, a `match` arm or its guard, a `defer` block | `YEV4061` | the branch taken, the iteration, the iterator position and the deferred list of that statement are not in the task's state |
| in a function the task body called | `YEV4062` | the call's frame is not in the task's state |
| of a value that is not a `Task` | `YEV3135`, and `YEV4059` where the program runs | `await` waits for the value `spawn` answered |

A queue whose tasks all wait for one another cannot finish, and the run says so instead of
ending as if the tasks had run: `YEV4060` names the tasks left and the task each was spawned
by. The same diagnostic answers a `join` inside a task that joins a task awaiting the joiner.

A task that fails ends the run where it stands, with its diagnostic, the way a panic does, and
the tasks behind it on the queue do not run. A task's error is not carried anywhere yet: `spawn`
takes `() -> Unit`, so there is no value for a failure to arrive in, and surfacing it is what a
`Task<T>` with a result will do rather than something this subset claims.

YEV-CONC-03 asks for checkpoints in long operations. A task body's own `await` is a checkpoint,
and a task body that loops has none: a loop cannot contain an `await` until the state a task
keeps grows to hold the loop's position, so a long loop in a task runs to its end. That is the
honest boundary of this subset, and it is why a task that must yield writes its `await`
between statements rather than inside a loop.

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
