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

The bootstrap compiler has no concurrency: a program is one thread of execution and
a call stack of at most 200 frames. This part is Phase 9 in
[../ROADMAP.md](../../ROADMAP.md).
