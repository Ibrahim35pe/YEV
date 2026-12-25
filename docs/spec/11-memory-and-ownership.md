# 11 — Memory, ownership and safety

**Status:** normative. **Merged from:** Draft §11, §11.1–§11.4.

This is one of the most important decisions in YEV. The proposed model draws on
ownership and borrowing in Rust, but it MUST be tuned so that the developer's
interface is simpler, through automatic inference and diagnostic tools.

## 11.1 The default model

**YEV-MEM-01.** Every value MUST have a clear owner, or be a simple value copied
according to the type's `Copy` conditions.
**YEV-MEM-02.** Ownership MAY be moved. After a move, the old name MUST NOT be used
unless the type is `Copyable` or the name has been re-initialised.
**YEV-MEM-03.** A shared borrow allows several simultaneous reads. An exclusive
borrow allows one modifying reference at a time.
**YEV-MEM-04.** The compiler MUST infer lifetimes in most cases. Explicit
annotations MUST be required only when they are necessary.
**YEV-MEM-05.** RAII and scopes MUST be used to release files, handles and
resources at the end of the scope.
**YEV-MEM-06.** Raw memory and unconstrained pointers MUST exist only inside
`unsafe`, with boundary isolation and additional checks.

## 11.2 Ownership and memory types

| Pattern | Function | Constraint |
| --- | --- | --- |
| Value | Small or copyable values. | The copy MUST be safe and its cost clear. |
| Owned | Exclusive ownership of data or a resource. | Two conflicting owners are not allowed without a sharing mechanism. |
| Borrowed | A read or write borrow. | MUST NOT outlive the owner, and a modifying borrow MUST NOT combine with nested reads. |
| Shared immutable | Read sharing between several consumers. | No asynchronous modification; the value is updated through a new copy or an actor. |
| Shared mutable | Mutable shared state. | Requires a `Mutex`, an `Actor` or a specific `Atomic`. |
| Foreign resource | A handle from an external system. | MUST NOT be released from a path that is not its owner. |

## 11.3 No garbage collector by default

**YEV-MEM-07.** The main path MUST NOT depend on a stop-the-world garbage
collector.
**YEV-MEM-08.** Arena memory regions, object pools or reference counting MAY be
added for specific interfaces, provided they do not break the ownership
guarantees. Any additional management pattern MUST declare its effect and its
cost.

## 11.4 Safety tools

- An ownership and borrowing checker in the compiler.
- Resource and handle leak analysis.
- A bounds-overflow and invalid-pointer detector in test environments.
- Analysis of uninitialised access and use after release.
- A checklist for every `unsafe` block, and an explanation of why it was needed.

**YEV-MEM-09.** Every `unsafe` block MUST carry a written justification that
records what the block relies on and why the safe alternative is not available.

## 11.5 The implemented subset

The bootstrap compiler has no pointers and no references: values are cloned and scopes are
a stack of maps. Its guarantee is narrower and honest: no undefined behaviour is reachable
from a YEV program, and integer arithmetic is checked, so overflow is a reported error
rather than a silent wrap.

**What is `Copyable` here.** Every type the language builds is a value and a copy of one is
a whole copy: the numbers, `Bool`, `String`, a tuple, an `Array<T, N>`, a `List<T>`, a
`Vector<T>`, a `Map<K, V>`, a `Set<T>`, an `Option`, a `Result`, an enum, a struct, a
function value and a `Range`. `push` and `subsequence` answer new values and change
nothing, which is what a copy means. So `YEV-MEM-02` has nothing to refuse for them: a
copy is not a move, and a name keeps its value after another name is bound to it.

**What is not, and what a move means.** A resource is not `Copyable`. A handle a program
opens has one owner; binding it to a second name moves it, the first name is dead, and
using the first name afterwards is refused where it is used, naming the line the move
happened on. That is the first rule this phase builds, because it is the one a program
meets first and the one a resource cannot do without.

**What arrives in this phase, in order.** A resource with RAII release, so a scope that
ends closes what it opened and a test can count the handles; the move rule over it; then
borrows, which need a reference to borrow through, and with them `YEV-MEM-03` and the
lifetime inference of `YEV-MEM-04`; then `unsafe` with its written justification
(`YEV-MEM-09`) and the test that every `unsafe` block in the repository carries one.

This part is Phase 5 in [../ROADMAP.md](../../ROADMAP.md).
