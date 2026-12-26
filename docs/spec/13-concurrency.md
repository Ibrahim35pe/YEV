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

The bootstrap builds a slice of the `TaskGroup` row: a group that can be cancelled and counted
(§13.4.7). Owning the members' results, and cancelling the rest when one member fails, wait for a
`Task` that carries an error instead of ending the run, which is why the second of the two is
unreachable here rather than merely unbuilt (§13.4.7).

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
- The task tree is what a diagnostic names. Every task is named after the task or the program
  that spawned it, and a report about a stopped run names the tasks in progress with their
  parents, the way a panic names the calls that led to it (part 12 §12.8). A parent does not
  finish before the children it spawned, so the name is the scope (§13.4.8).

The shapes in §13.3 are the target shape, not the built one: `spawn<T>(operation: async () -> T)
-> Task<T>`, `sleep`, `withTimeout` and `channel` are what this part is aiming at, and §13.4
states exactly which of them exist today and what the rest will have to keep.

### 13.4.1 The queue

`spawn<T>(f: () -> T) -> Task<T>` puts a call of `f` on the queue and answers the task;
`join<T>(task: Task<T>) -> T` runs the queue, in the order the tasks were spawned, until that
task has finished, and answers what its body returned; and a run drains what is left of the
queue before it ends, so every spawned task runs once. A task cannot wait for itself (`YEV4055`), and a `Task` is a handle with no equality and
no place as a `Map` key, because the queue it names changes under it. `spawn`, `join`, `cancel`
and `await` are builtin functions rather than keywords, so `spawn` left the reserved list of
part 06 §6.2 when it gained a meaning.

A task body is a function body, so `return` ends it where it stands and the statements after it do not run, whether the task is spawned or the function is called.

The queue hands a task control, and the task keeps it until an `await`. Nothing preempts a
task, no statement counter decides whose turn it is, and a task that never awaits runs to its
end before the next task on the queue starts. "One statement at a time" names the state the
queue holds between suspensions, not a quantum the queue takes back: a task that is not waiting
is not interrupted, and the order two tasks print in is the order they were spawned.

A task body is a function value: a function declared with `fn`, or a closure, whose captured
names become the task's own scope. The closure form is open only where the names in scope hold
neither a `File` nor a `TaskGroup`, because a closure copies every name it can see and both of
those are refused as a capture (`YEV3096`, `YEV3137`); a member of a group is therefore always a
named `fn`. A function value that takes a parameter is refused (`YEV3131`), because a task body
is called with nothing.

### 13.4.2 Suspension

`await(t: Task<T>)` is the only suspension point. It answers nothing: a task's result is read
with `join`, because an `await` is a statement of a body and the value it would answer has
nowhere to go until `await` widens to expressions. If `t` has finished, the statement after the
`await` runs at once. If it has not, the task goes back on the queue behind the tasks already
there, with its remaining statements, its index into them, its scope and the blocks it
deferred, and the queue carries on. That is real suspension: the task's state is kept and
resumed, and nothing about the order depends on the machine. The queue is therefore first in,
first out, and a suspended task goes to its tail, so the order after a suspension is fixed by
the program.

The state a suspended task keeps is a stack of frames and the task that spawned it. A frame is
the statements of a function's body, the index of the one that runs next, the scope it has
bound, and the blocks that scope deferred (§13.5.1); the task that spawned it is what a
diagnostic uses to name the task tree, which YEV-CONC-05 asks for: a run that cannot finish
names the tasks left and the task each was spawned by.

A task suspends only between the top-level statements of the frame that is running, which is the
body of the task or the body of a function it called. `await` is refused anywhere else, each
with its own code:

| Where `await` is written | Code | Why it cannot suspend there |
| --- | --- | --- |
| outside a task body | `YEV4058` | the program's own statements are not a task, so there is no queue to wait in |
| inside a bigger statement: a block, an `if`/`else` arm, a `match` arm, or a `while`, `loop` or `for` that is itself inside one | `YEV4061` | the branch taken and the deferred list of that statement are not in the task's state; a loop at the top level of a frame's body does have a position (§13.5.3) |
| in a called function, but not as a whole statement of it | `YEV4061` | the position of the statement around it is not in the frame |
| in a `defer` block of the task body | `YEV4063` | the deferred blocks run when the body ends, and the queue holds a task's remaining statements, not what it deferred |
| of a value that is not a `Task` | `YEV3135`, and `YEV4059` where the program runs | `await` waits for the value `spawn` answered |

A queue whose tasks all wait for one another cannot finish, and the run says so instead of
ending as if the tasks had run: `YEV4060` names the tasks left and the task each was spawned
by. The same diagnostic answers a `join` inside a task that joins a task awaiting the joiner.

A task that fails ends the run where it stands, with its diagnostic, the way a panic does, and
the tasks behind it on the queue do not run. A task's error is not carried anywhere yet: a task
answers the value its body returned, and there is no place in `Task<T>` for a failure to arrive
in, so surfacing one is what a result type in `Task` will do rather than something this subset
claims.

### 13.4.3 A task's result

A task body is a function body, so its `return` answers a value, and that value is the task's
result. `join<T>(task: Task<T>) -> T` answers it, and it can be read once the task has finished
and as often as the program likes. `spawn<T>(f: () -> T) -> Task<T>` is how the result's type
reaches the task: the type argument is the body's return type, so a body that answers nothing
gives a `Task<Unit>`.

A task that was cancelled before the queue reached it never ran, so it produced no value:
joining it is refused (`YEV4064`) rather than answered with a value that does not exist. That
is the honest half of cancellation this subset has, and the other half, a running task that
stops at a checkpoint, is what comes next.

A `Task<T>` is still a handle with no equality and no place as a `Map` key: two tasks are the
same only when they are the same value, and the queue a handle names changes under it.

### 13.4.4 What crosses a task boundary

YEV-CONC-01 asks that a value crossing a task boundary be `Sendable` or transfer its
ownership. This build has two types that cannot cross: a resource, because a `File` belongs to
the scope that opened it and is released when that scope ends, and a `TaskGroup`, because a copy
of a handle would be a second owner of the same members. The rule for a resource is enforced in
the three places a value can cross:

| The crossing | Where it is refused |
| --- | --- |
| a closure capturing a handle, handed to `spawn` | `YEV3096`, when the closure is checked: a resource is not captured by an anonymous function |
| a task body reading a `File` the program opened | `YEV4066`, when the task runs and the name is read |
| a task's result being a `File`, or a `File` written as a field, an element or a type argument | `YEV3095`, where the type is written or where the body's return type is read: a resource is not a parameter, a return type, a field or an element of another type |

A task may open a file of its own: the handle is bound in the task's scope, and the task reads
and releases it there, which is the ordinary rule and not an exception.

A `TaskGroup` is refused as a closure capture, as a task's result, as a field, an element or a
type argument, and as a `==` operand (§13.4.7), which is every crossing a value has; a `Map` key
is a type argument, and is refused with the rest. A task body that reads the program's group is
refused when it runs (`YEV4068`), for the reason the third refusal exists: a copy in another
scope would let `cancel_group` stop members that scope does not own.

Everything else crosses: numbers, `Bool`, `String`, `Unit`, a `Task<T>` and the composite types
built from them, because a value of those is copied and the copy belongs to whoever holds it.

The check is written against `File` because `File` is the only resource this build has. When a
second one arrives - a `Channel`, a socket - the rule is about resources, not about `File`, and
the three refusals generalize with it rather than gaining a case of their own. That is the
whole of `Sendable` this subset needs, and it is why the rule is written as what cannot cross
rather than as a trait a type must implement: there is no way in this build to declare a type
that holds a handle indirectly, because a `File` cannot be a field, an element or a type
argument either.

### 13.4.5 Cancellation stops a running task

A task asked to stop stops between two of its statements. `cancel(task)` is asked once, and the
task it names is not interrupted where it stands: the queue reaches it again, and before it
runs its next statement it sees that it was asked to stop, runs the blocks its scope deferred,
and ends. That is why a statement is the checkpoint YEV-CONC-03 asks for, and why a task that
never returns to the queue - one long loop, one long call - cannot be stopped: it holds the
thread until it finishes, and nothing in this build takes the thread away from it.

A stopped task produced no value, so `join` on it is refused (`YEV4064`), the same as a task
cancelled before it started.

Two blocks a task deferred run last in, first out, the way a block's own deferred blocks run
(part 10 §10.1), and that holds when a task stops at its checkpoint as well: the blocks it
deferred before it was asked to stop still run, in the order it deferred them.

YEV-CONC-03 asks for checkpoints in long operations. A task body's own `await` is a checkpoint,
and a task body that loops has none: a loop cannot contain an `await` until the state a task
keeps grows to hold the loop's position, so a long loop in a task runs to its end. That is the
honest boundary of this subset, and it is why a task that must yield writes its `await`
between statements rather than inside a loop.

`cancel(task)` is the cancellation rule: a task that has not started is skipped when the queue
reaches it, and a task that is running stops at its next statement, which is the checkpoint
cancellation reaches (§13.4.5). The program carries on either way.

### 13.4.6 A failure names the task tree

YEV-CONC-05 asks that a diagnostic show the task tree and the parent relationships. Any
diagnostic raised inside a task carries the task that raised it and the task that spawned that one, as the end of
its message: `panic: boom (in task 2, spawned by task 1)`. The inner task names itself, and the
tasks the error passes through on its way out add nothing to it, so the message names the task
that failed rather than the chain of tasks that waited for it. The calls inside the task are
named the way a panic names a call stack, one `(at `name`, line N)` for each frame the failure
passed through (§13.5.1), so a failure inside a function a task body called names the function
and the task.

### 13.4.7 A group of tasks

This is a slice of the `TaskGroup` row in §13.1, and §13.1 says so under its table. A group is a
set of tasks one part of a program owns together, and the build has five calls for it:

| Call | What it does |
| --- | --- |
| `group() -> TaskGroup` | an empty group |
| `spawn_in(g: TaskGroup, f: () -> T) -> Task<T>` | puts a call on the queue as a member of `g`, and answers the member's task |
| `join_group(g: TaskGroup) -> Unit` | runs the queue until every member has finished |
| `cancel_group(g: TaskGroup) -> Unit` | asks every member to stop |
| `group_live(g: TaskGroup) -> Int64` | how many members have not finished |

These are scope-free names rather than the `withTaskGroup` of part 20, because this build has no
builtin that takes a block of statements: a block form needs a closure whose body the callee
runs, and a task body is a statement list the queue resumes rather than a closure. Part 20 should
record `withTaskGroup` as the target and this as the slice that exists, the way §13.3 records the
target shapes.

`join_group` answers `Unit`, because a member's value is read from the member's own `Task<T>`
with `join` (§13.4.3) and a group is not the owner of it. Owning the members' results, and
cancelling the rest when one member fails, is not merely unbuilt: it is unreachable in this
build, because a failure in a task body is not a result at all and ends the run with its
diagnostic (§13.4.9), so there is no moment at which a group learns that one member failed while
the others are still there to cancel. A group whose members await one another
is refused by the queue itself (`YEV4060`), exactly as any queue that cannot finish is.

`cancel_group` asks every member to stop, and the state a member is in when it is asked is
settled by the queue. A member that has not started is skipped when the queue reaches it, and a
member that has finished is untouched; those are the two states a member is in when its group is
cancelled. A member in flight - one that started and suspended - is not one of them, and the
reason is the queue: a member is reached after every task it can name. A task body reads the
program's names and every task the program spawns is on the queue before a member that a task
spawns, and a member is a named `fn` rather than a closure, because a closure written in a scope
that holds the group is refused as a capture (`YEV3137`), so the task a member awaits has always
finished by the time the member runs. The checkpoint and the group therefore never
meet: cancellation reaches a running task through `cancel(task)` from another task (§13.4.5), and
a group stops the members that have not started. The count `group_live` answers is still
meaningful after `join_group`: a member asked to stop is counted until the queue reaches it,
because it is still on the queue to be skipped.
The phase's third acceptance item is written that way - a cancelled group, drained by
`join_group`, leaves no running member - and a count read straight after `cancel_group` proves
nothing on its own. That item is about the group's direct members, because `cancel_group` is not
transitive: a member that owns a group of its own is a task whose own group belongs to that task,
and nothing here promises anything about it.

The same limit §13.4.5 states applies to a group: a member that never returns to the queue, one
long loop or one long call, runs to its end, so a group holding one does not reach zero live
until that member finishes. The acceptance item says "no running member" about the direct
members that return to the queue, which is what this build can promise.

A cancelled group is not closed: `spawn_in` on it is accepted, and the new member stops at once
when the queue reaches it, because it has not started. Closing a group would need a state and a
diagnostic for a call on it, and this slice does not have one. `cancel_group` is not transitive:
it asks the members it owns, and a member that owns a group of its own is a task whose own group
belongs to that task. No program here reaches a state where that difference shows, because the
program's own statements are the only place a group is cancelled and they run before the queue
drains, while a task body cannot read the program's group at all (`YEV4068`): the rule is stated
for the scope the group will have when a task can make one that outlives it.

A `TaskGroup` does not cross into a task, for the reason §13.4.4 gives: a copy would be a second
owner of the same members, and `cancel_group` from inside that task would stop the outer group's
members. It is refused as a closure capture, as the result of a task, as a field, an element or
a type argument, and as a `==` operand, each with `YEV3137` and the one message that states the
rule, and a task body that reads the program's group is refused when it runs (`YEV4068`). A `Map`
key is a type argument and is refused with the rest.

A group does not add a new kind of scope: it is a set of tasks, and the parent of a member is
the task or program that called `spawn_in`. The scope a task has is the one §13.4.8 states, and
a member's children are waited for the same way any task's are.

### 13.4.8 A parent does not finish before its children

A task does not finish before the tasks it spawned. A body that ends while a task it spawned has
not finished leaves the task waiting: it is not on the queue, because it has nothing left to run,
and it is not finished, because its scope has not ended. The last of its children to finish
finishes it, and that carries up the tree, so `join` on a task answers when that task and
everything it spawned have finished.

A task waiting for its children is live, not finished. `group_live` (§13.4.7) counts a member
that has ended its body and is still waiting, because it has not finished; the value its body
answered is recorded when the body ends, and `join` answers it once the children do.

`cancel` on a waiting task asks nothing of its children. The task was asked to stop and has no
statement left to stop at, so it finishes when its children do; a child is stopped by cancelling
the child, which is what `cancel(task)` names.

A child that waits for the task that spawned it is a queue that cannot finish, and `YEV4060`
names both: the parent is waiting for its children and the child for the parent (§13.4.2).

This is what makes §13.1's "a task MUST be inside a parent scope" true of the build. Every task
is spawned by a task or by the program, and a spawning task's scope does not end before the task
it spawned: a task is inside its parent's scope because the parent's scope is the interval from
the `spawn` call to the child's end. There is no way to write a task outside a scope, and none to
outlive the scope that made it.

### 13.4.9 What this subset does not do

What remains unbuilt in this part is the vocabulary and not the machinery: `task`, `select`,
`isolate` and `unsafe` are reserved words with no meaning (`YEV1010`), and `Mutex` and `Atomic`
from §13.1 are not types (`YEV3017`). The waits are built: `sleep` on real time (§13.5.6),
`Channel<T>` with `channel`, `send`, `receive` and `close` (§13.5.7), an actor as the shape those
make, a task looping on `receive` (§13.5.8), `Stream<T>` as the receive-only view of a channel
with `stream` and `next` (§13.5.9), and `with_timeout`, which runs an operation as a task of its
own with a deadline beside it (§13.5.10). The word `actor` is still reserved and still has no
meaning of its own (`YEV1010`), because this subset gives the construct no keyword.
`async` is a keyword on a declaration (§13.5), and the waits it needs are below. Of the standard
concurrency interfaces §13.3 writes, `spawn`, `sleep` and `channel` exist in the shapes §13.4.1,
§13.5.6 and §13.5.7 give them, and `withTimeout` exists as `with_timeout`, in the shape §13.5.10
gives it: a duration, an operation that takes nothing, and an answer that may be `none`.
`Mutex` and `Atomic` from §13.1 are not types (`YEV3017`).

Every wait this part builds is one thing: a wait that starts inside something a task's state does
hold. `async` on a signature is a call that may suspend, and
phase 9B gave a task's state the frames that makes it legal (§13.5.1); before that, `await` in a
called function was refused (`YEV4062`, retired). `Channel` is a receive that waits where it is written, which is a
call; `Stream` is the same wait over a sequence (§13.5.9); `sleep` is that wait on the queue's
clock (§13.5.6); the loop a mailbox needs is the one §13.5.3 put in the task's state (§13.5.8);
`with_timeout` is that wait with a deadline beside it (§13.5.10).

What they wait for is one thing: a task's state that holds a call's frames and a loop's
position, so a task can suspend inside a call and inside an iteration rather than only between
the statements of its body. That was a different interpreter, not a wider statement list: the
interpreter before Phase 9B evaluated a body by recursing into calls, and a frame on that stack
could not be kept and resumed. Phase 9B built the frame stack (§13.5.1), so a task now suspends
inside a call and `await` is no longer the whole of suspension; a loop's position is the
increment §13.5.3 made, so the loop a mailbox needs can suspend. That is what Phase 9B built,
and this part is waiting on nothing.

A task's result has a place (§13.4.3), the boundary rule is enforced (§13.4.4), a running task
stops at its next statement (§13.4.5), a failure names the task that raised it (§13.4.6), a
group of tasks exists (§13.4.7), and a parent does not finish before its children (§13.4.8); a
failure in a task body is still not a result at all, and it ends the run with its diagnostic the
way a panic does.

## 13.5 The resumable interpreter (Phase 9B)

Phase 9B is the phase that makes a task suspend inside a call and inside a loop. This section is
its design, and §13.5.1 to §13.5.3 are built: a task's state is a stack of frames, a call to a
function that may suspend pushes one, `async` is a keyword on a declaration, `await` written as
a whole statement of a called function suspends the task and resumes it there, and a loop at the
top level of a frame's body keeps its position so a wait inside it resumes in the same iteration.
`sleep` is built on the clock the queue keeps (§13.5.6) and `Channel` is built (§13.5.7). The
rest is not built: `Actor`, `Stream` and `withTimeout` do not exist (§13.4.9), and the shapes
below are what the rest of the phase will make true.

### 13.5.1 The shape the evaluator takes

Before Phase 9B the evaluator ran a task body by recursing: a statement that called a function
called it in Rust, and the frames that led to were Rust frames. A task's state was a statement
list and an index (§13.4.2), so a task could be kept and resumed between statements and nowhere
else. That shape showed from outside as two rules: `await` in a called function was refused
(`YEV4062`, retired by §13.5.1), and a loop in a task body had no checkpoint (`YEV4061`), which
§13.5.3 replaced.

Phase 9B replaces it with a frame stack the interpreter owns. A task's state becomes:

- a stack of frames, innermost last, where each frame is a function's name, the statements of
  its body, the index of the statement that runs next, the scope it has bound, and the blocks it
  deferred;
- for each frame, the loops it is inside: the loop statement and its position, so an iteration
  can be left and entered again (§13.5.3);
- the call site in the frame below that pushed each frame, which is where that frame resumes.

A call to a function that may suspend pushes a frame rather than recursing. A function may
suspend when its body contains a wait, when it calls a function that does, or when it is
declared `async`; the checker works that out once, transitively, so it is a property of the
declaration and not a guess at the call site. A call to an `async` function is refused where the
caller cannot suspend, which is the program's own statements: a function that calls one becomes
a function that may suspend itself, so the refusal is the program's and not a function's.

A call through a value is a call all the same, so the property travels with the value. A
function's type says whether it may suspend: `let f = load;` binds a value of type
`() -> Int64 (may suspend)`, a call through `f` is a call that may suspend, and it pushes a
frame exactly as a call by name does. An anonymous function's body is a body a frame can keep,
which is what makes it a task body (§13.4.1), so a wait and a call that may suspend are legal in
it; its type says whether its body turned out to do either, and a call through that value pushes
a frame too. A function that may suspend is a different type from one that does not, so it is
not passed where a written function type does not say it may suspend (`YEV3016`): a call through
that parameter is a call the checker cannot see, and a program that took it would start the
function and fail inside it after its side effects. That is why the property is part of the type
rather than a fact about a name.

What the property cannot do is make a body that calls through a value one that may suspend: the
checker works that out from the names a body calls, and a call through a binding has no name it
can follow. A function whose body calls through a value and may suspend says so on its
declaration with `async`, which is the word for a promise the checker cannot read off the body.

### 13.5.2 Where a wait may be written

A wait is a call that gives the queue a turn: `await`, `sleep`, `receive` on a `Channel`, `send`
on a full one, and the body of `withTimeout`. A wait is written as a whole statement of the frame
it appears in, and the call that suspends is written as a whole statement of its caller, so the
frame below resumes at the statement after the call. Anywhere else, inside a bigger expression,
as a branch, or in a `defer` block, it is refused with the codes §13.4.2 already gives, now
stated about a frame rather than about a task body; a `send`, a `receive` or a `sleep` written
there is `YEV4074` (§13.5.6, §13.5.7).

That is narrower than "suspend anywhere", and it is the honest boundary of this design: a value
half-computed on an operand stack would have to be part of the frame, and the operand stack stays
inside a statement. `let data = loadData();` suspends. `let n = loadData() + 1;` is refused, and
says which part of it cannot wait.

### 13.5.3 Loops

A `while`, `loop` or `for` written at the top level of a frame's body records its position in
that frame, so a wait inside the loop body is resumable: the frame keeps the loop statement, the
iteration, and what a `for` needs to advance. A `while` reads its condition again when an
iteration ends, a `loop` goes round until `break`, and a `for` walks the values it took when the
loop started, so a range never becomes a list and a collection is read once. `break` ends the
loop and the frame carries on after it; `continue` ends the iteration and the loop turns; a
`return` leaves every loop the frame is inside, and each iteration runs the blocks it deferred as
it goes. The scopes an iteration binds are the frame's while it runs, so a suspension inside one
keeps them with the frame.

A loop inside a loop body is resumable for the same reason: its position is in the frame, one
level down, and the iteration that suspends is the innermost one. A loop written inside a bigger
statement keeps the rule §13.5.2 gives: a wait inside it is refused, because the position of the
statement around it is not in the frame.

### 13.5.4 What does not change

The queue and its order, `join`, `cancel` and the checkpoint, the task tree a diagnostic names,
the boundary rule, `TaskGroup`, and a parent that does not finish before its children are all as
§13.4 states them. Three things follow from the frame stack and are worth saying:

- `async` on a signature adds a property to a function, that it may suspend. It does not add a
  second kind of task: an `async` call is a frame on the caller's task, not a new task on the
  queue.
- An `Actor` is a task whose body loops on `receive`. Its state is a name bound in its frame's
  scope, which no statement outside the body can name, and only the body's own statements change
  it; a message is the only way a value gets in (§13.5.8). A task the body spawns is handed copies
  of the values it captures, and a copy is not the state.
- A `Channel` is a queue of values with a capacity and a close. `receive` on an empty one and
  `send` on a full one are waits, which is why a channel needs the frame stack and not a builtin
  that answers `none`.

### 13.5.5 The order of the increments

1. The frame stack, a function that may suspend, and `async` on top of it. The acceptance is a
   task that suspends inside an `async` call while another task runs.
2. Loops with a position, so a wait inside a loop body resumes.
3. `sleep` on the clock the queue keeps (§13.5.6): the acceptance is a `sleep` that suspends the
   task and not the queue.
4. `Channel`: capacity, close, `send` and `receive` as waits (§13.5.7).
5. `Actor`: a task looping on `receive`, answering two senders with its state changing once per
   message (§13.5.8).
6. `Stream` and `withTimeout` on the same machinery. A `Stream<T>` is the receive-only view of a
   channel (§13.5.9): `stream(queue)` makes one from a `Channel<T>`, `next(stream)` is the wait
   `receive` is and answers `Option<T>`, and a program that holds the stream cannot send on it or
   close it, which is the half of the mailbox gap §13.5.8 records that a type can close.
   `with_timeout(milliseconds, operation)` is the same wait with a deadline (§13.5.10): the
   operation runs as a task of its own, and the caller answers its result, or `none` when the
   time is out and the task has been asked to stop.

### 13.5.6 The clock

`sleep(milliseconds)` is a wait. The task goes back on the queue with the moment it is due, and
the queue runs whatever it can in the meantime; when nothing on it can run and a task is asleep,
the queue waits until the earliest deadline and carries on. That is real time and not a clock
the program can read: there is no `now`, so nothing a program does depends on when it ran, and a
case can say what a task prints without saying how long anything took.

A task that is asleep is not a task waiting for another one, so a queue whose only task is asleep
waits for it rather than saying that nothing can finish (§13.4). The duration is a whole number of
milliseconds and not a negative one: a negative duration is one that has already passed, and
answering it as no wait at all would hide a program that meant something else. A `sleep` is a
statement of the frame it is written in, like every other wait (§13.5.2): one written in a loop
body at the top level of the frame comes back to its iteration, and one written inside a bigger
statement is refused (`YEV4074`), and one written in a `defer` block is `YEV4063`, which says what
a `defer` block is: it runs after the statements of the body, so a wait written in it would wait
after the task had finished rather than where it is written.

### 13.5.7 Channels

A `Channel<T>` is a queue of values with a capacity and a close, made by `channel(capacity)`; the
place it is made says what it carries (`let queue: Channel<Int64> = channel(2);`), because a
channel whose values are not written anywhere is one nobody can receive from. `send(queue, value)`
puts a value on it and `receive(queue)` takes the next one, answering `Option<T>` so that a closed
channel has something to answer. `close(queue)` says no more values will be sent.

Both are waits. `send` on a full channel and `receive` on an empty one put the task back on the
queue at the same statement, which runs again when the other side has acted: a receiver has made
room, or a sender has put a value there. A channel that is closed and empty answers `none`, and a
`send` on a closed channel is refused (`YEV4071`), because no task will receive it. A task waiting
on a channel that nobody sends to is a queue that cannot finish, and `YEV4060` says so.

A `send` or a `receive` is a statement of the frame it is written in, the way `await` is
(§13.5.2): the task comes back to that statement, which is why the statement is written whole
and a wait inside a bigger one is refused (`YEV4074`). A wait written in a loop body at the top
level of the frame comes back to its iteration, the innermost one when the loops are nested
(§13.5.3), so a loop that receives a value per pass takes the next value rather than the one it
took before.

This build's channels are buffered: a capacity below one is refused (`YEV4072`) rather than
answered as an unbuffered channel it does not have. A channel is a handle two tasks share, so it
is copied rather than moved, it has no equality and no ordering, and it is passed to a task the
way a value is: it is what the tasks are given to talk to each other with.

### 13.5.8 Actors

An `Actor` is a task whose body loops on `receive`, and the loop is the whole of the construct:

```yev
let mailbox: Channel<Int64> = channel(4);
let counter = spawn(fn () -> Unit {
    var total = 0;
    loop {
        let message = receive(mailbox);
        if (message == none) {
            break;
        }
        total = total + (message ?? 0);
        send(answers, total);
    }
});
```

`total` is the actor's state. It is a name bound inside the body's own scope, so no statement
outside the body can name it, and only the body's statements change it; the mailbox is the only
way a value from outside gets in, and a second channel is how an answer gets out. `send` and
`receive` are the waits §13.5.7 gives, written as statements of the frame, and the loop's
position is in the task's state (§13.5.3), so the actor suspends between one message and the
next and resumes in the same iteration.

There is no `actor` keyword in this subset, and that is a decision rather than a gap. §13.3 gives
no actor function beside `spawn` and `channel`, and §13.5.4 defines an actor as a task whose body
loops on `receive`: the two pieces the language already has make the shape, and a keyword would
add a second way to write a task body with a second set of placement rules to enforce, which is
the trap §13.5.2 exists to avoid. What a keyword would add is a boundary the checker could
enforce; what the shape gives is a boundary the program cannot cross anyway, because a name bound
in a body is not reachable from outside it. The word `actor` stays reserved (§6.2) for the phase
that decides whether the keyword is ever worth it, so a program cannot come to depend on it as a
name.

What the mailbox does not enforce is who may take from it. A `Channel<T>` is one handle with two
ends, so a task the actor's body passes the mailbox to can `receive` from it and take a message
meant for the actor; the reviewer of this phase ran exactly that and the program was accepted.
The boundary an actor's mailbox gives is the boundary a name gives, not one a type gives. A
`Stream<T>` closes the half of it that a type can (§13.5.9): the body that owns the state is given
the stream, so it can take from the mailbox and cannot send on it or close it. The other half
needs a send-only handle, which is a capability on one end of a channel that §13.1 does not have,
and it is recorded for a later phase rather than built here.

What the shape costs is the end of the loop: an actor waits for a message, so it finishes when a
sender closes the mailbox and `receive` answers `none`. A mailbox nobody closes is a task waiting
for a message that never comes, and the queue says so (`YEV4060`). That is why the close belongs
to the sending side: the program's own statements cannot wait (§13.5.2), so a program that
spawns an actor, joins its senders and only then closes the mailbox has already drained the queue
to a point where the actor is waiting and nothing else can run.

### 13.5.9 Streams

A `Stream<T>` is the receive-only view of a `Channel<T>`. `stream(queue)` makes one from a
channel, and `next(stream)` is the wait `receive` is: it answers the next value the channel
carries, waits while the channel is empty, and answers `none` once the channel is closed and
empty. The place a stream is made says what it carries, because a stream whose values are written
nowhere is one nobody can read a value out of (`YEV3144`), and a stream and its channel carry one
type (`YEV3147`); a value that is not a channel at all is `YEV3146`.

What a stream takes away is the other end. A program that holds the stream cannot send on the
channel and cannot close it: `send` and `close` refuse a stream (`YEV3143`), and `receive` does
too, because a stream is not the handle both ends hold. What it adds is the boundary an actor's
mailbox wants (§13.5.8): the body that owns the state is given the stream and the tasks that send
to it are given the channel, so the body can take and cannot send, and the senders can send and
cannot take through the stream. A task given the channel can still `receive` from it, which is
the half of that gap a type cannot close without a send-only handle, and that half is recorded for
a later phase.

A stream is a handle two tasks share, so it is copied rather than moved, it has no equality and
no ordering, and it is passed to a task the way a value is. `next` is a wait like the others: it
is a statement of the frame it is written in (`YEV4074`), it comes back to its own statement when
the channel has nothing, and a loop at the top level of a body keeps its iteration (§13.5.3), so
a loop that reads one value a pass reads the next value rather than the one it read before. The
pair of codes a reader meets here is the pair `receive` has: a wait written inside a bigger
expression is `YEV3140`, and a wait written as a statement inside a bigger statement is
`YEV4074`.

### 13.5.10 Timeouts

`with_timeout(milliseconds, operation)` runs `operation` as a task of its own and answers what it
answers, or `none` when the time is out first:

```yev
let answer = with_timeout(500, fn () -> Int64 {
    return load();
});
```

The operation is a function that takes nothing, because it runs as a task body and a task body
takes nothing (`YEV3149`); a value that is not a function is refused where it is written
(`YEV3148`), and so is a duration below zero (`YEV4077`), for the reason §13.5.6 gives.

The wait is the one the other waits are. It is a statement of the frame it is written in
(`YEV4074`, `YEV4063`), and the statement comes back to itself while the operation has not
answered, which is how it finds the task it started instead of starting another: the call's
statement is the key. A task of its own is what makes the deadline possible at all, because a
task that is inside a call cannot be interrupted; a task asked to stop stops at its next
statement (§13.4.5), so a time-out wakes a sleeping task and lets one blocked on a channel run
the statement that stops it, rather than waiting for what it was waiting for.

A caller waiting on a deadline is not on the queue. It has to be, because the operation may do
its work in tasks of its own and join them, and a join runs the queue until it is empty: a caller
sitting on the queue would keep it non-empty while the operation was inside its own join, and
neither would ever finish. So the waiting task is put aside with the task it started and the
moment it is due, and comes back on the queue when that task finishes, or at the moment it is due
with the task asked to stop.

A deadline stops the work and not only the answer. When the time is out the operation is asked
to stop, and every task it spawned is asked to stop with it, down the tree it started: a task
that is asleep or waiting on a channel is woken and stopped before it runs its next statement,
and a task spawned by one already asked to stop is born stopped. So a program cannot leave a task
behind an operation and have it write after the answer, and the answer `none` means the work
stopped rather than that the caller stopped listening. What it cannot do is stop a task in the
middle of a statement: that task stops at its next one, which is where every stop in this part is
observed (§13.4.5).

What it costs is that the operation cannot read the caller's names: it is a task body, and a task
body is a closure that carries what it captured (§13.5.1). What it does not do is raise: a
time-out is `none`, not an error, so a program that needs to tell "finished" from "did not
finish" reads the option rather than catching something.
