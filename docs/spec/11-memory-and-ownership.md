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
using the first name afterwards is refused where it is used, naming the name that holds
the handle now. That is the first rule this phase builds, because it is the one a program
meets first and the one a resource cannot do without.

**What arrives in this phase, in order.** A resource with RAII release, so a scope that
ends closes what it opened and a test can count the handles; the move rule over it; then
borrows, which need a reference to borrow through, and with them `YEV-MEM-03` and the
lifetime inference of `YEV-MEM-04`; then `unsafe` with its written justification
(`YEV-MEM-09`) and the test that every `unsafe` block in the repository carries one.

### The resource this phase builds

`File` is the first resource the language has, and the first type that is not
`Copyable`. `open(path: String) -> File` opens a file for reading; `create(path:
String) -> File` opens one for writing and truncates what was there; `read_text(file:
File) -> String` reads from the handle's position to the end; `write_text(file: File,
text: String) -> Unit` writes at the position. `File` is a builtin type name, so no
declaration may take it (part 09 §9.1). A resource is not printable (`YEV3023`) and not
comparable (`YEV3097`), and a path that cannot be opened or written is a run-time error
that names the path, because the program cannot know before it runs whether the file is
there. A path that is not absolute is resolved against the program's working directory,
which is the directory the run was started in; a run may be given a directory of its own,
which is what lets several programs run in one process without writing to the same file.

**The scope that opens a resource owns it, and the end of that scope releases it.**
Every value has an owner (YEV-MEM-01); for a resource the owner is the scope that ran
the `open` or the `create`. When that scope ends — because its statements ran out,
because of a `return`, a `break`, a `continue`, or an error — the handle is released
exactly once (YEV-MEM-05). A file opened for writing is flushed at release, and that is
what makes the release observable: a program that writes and then leaves the scope that
opened the file has written, and one that writes and never leaves it has not.

**A write is the filesystem's before the call returns.** `write_text` flushes what it
wrote, so a write the filesystem refuses - no space, a full device, a descriptor that
cannot take it - stops the run at the call, prints its diagnostic there, and reaches
nothing after it. The rule is stated because the alternative is a program that loses the
bytes and says nothing: a failure held until the scope's release is a failure the program
has already run past, and a program that prints "saved" before the flush has told the
user something untrue. The same rule holds on both paths a program can run on, so a run
that meets a write it cannot do stops at the same statement with the same sentence and
the same output behind it, whichever path ran it.

**A resource does not leave the scope that opened it, in this increment.** Carrying it
out is the move rule (YEV-MEM-02). A handle that escaped before that rule existed would
be a handle released while a name still held it, which is a use after release no check
here can see, so this increment refuses the escape instead of pretending to check it:

- a resource type written anywhere but on a `let` or a `var` binding is refused
  (`YEV3095`): a parameter, a return type, a field, an element type, a type argument;
- a resource value placed in a container, in a tuple, in a struct, in a closure's
  capture, passed as an argument, returned, or assigned to a name is refused
  (`YEV3096`). An `Option` and a `Result` are containers: `some(handle)`, `ok(handle)`
  and `err(handle)` are refused, because a `?File` or a `Result<File, E>` is a value a
  task could be handed, and the type they would be written with is refused first
  (`YEV3095`). A `?File` may be written on a binding and holds no handle: the only value it
  can have is `none`, so `let held = other;` where `other` is one copies an empty option and
  nothing more. A handle bound to a second name is a move, not a copy, and the first name is
  refused from then on (`YEV3099`). A binding that holds a handle may hold a handle opened again in the same
  scope, `out = create(path)`, because both handles belong to that scope and both are
  released with it; any other assignment would give a handle a second owner, or carry
  it out of the scope that owns it.

Both say one thing, that a resource stays where it was opened, and the move rule
replaces them with the rule that says where it may go. Nothing else about the resource
changes when that happens, which is why the increment is worth landing on its own.

### The move rule over a resource

A handle is owned, so it can be moved, and a move is the first thing a program does
with one: `let g = h;` gives `g` the handle and leaves `h` with nothing. The two names
are not two handles and not two owners: nothing is copied, the handle is released once,
and it is released by the scope that owns it after the move, which is the scope the move
happened in. A move into a scope that is ending sooner hands the handle to that scope,
so a handle moved into an inner block is released when that block ends, not when the
block that opened it does.

**After a move, the old name is dead** (YEV-MEM-02). Using it is refused where it is
used, naming the name that holds the handle now (`YEV3099`), because the fix is to read
that name or to bind this one again, and neither is guessable from "this value was
moved". The checker has no source text of its own, so the diagnostic names the owner
rather than the line; a name and the line it is on are what a reader needs, and the name
is the one that answers the question. A name that was moved can be bound again,
`h = create(path)`, and then it is a name with a handle like any other.

**What a move does not reach yet.** A handle still does not travel into a parameter, a
return type, a field, a container, a tuple or a closure's capture: a parameter would
have to own what it is given and give it back, a container would have to own what it
holds and release it with its own last owner, and a capture is a copy. Those are the
places `YEV3095` and `YEV3096` keep refusing. A borrow is built, but it is a call
argument with the one lifetime this bootstrap has, so it does not reach them either: the
phase that gives a reference a lifetime of its own, and the phase that builds
collections which own their elements, are where they open.

**A move goes into a scope that outlives the one it leaves, or into one that ends with
it.** A move into an inner block is sound, because the block ends before the scope that
opened the handle. A move into a loop body is not: that body's scope ends with every
turn, so the first turn would release a handle a name outside the loop still holds, and
the second turn would use it. The checker refuses that move (`YEV3100`) and names both
ways out: move the handle before the loop, or open it inside the body. A name bound
again is a different binding when it is bound in a different scope, so an inner `let`
with the same name neither revives the moved name nor hides the fact that it was moved.

**The interpreter moves with the rule.** The scope that owns a handle is the scope the
runtime releases it in, so a move transfers the handle between the runtime's per-scope
lists: a checked program's release happens once, in the scope that ended up owning it.

### Borrows, and the lifetime they have

Everything the language builds is a copy, and borrowing a copy buys nothing: the
borrower cannot change what the owner sees, so a borrow of a number or a list is a
longer way to write a copy. A resource is the one thing worth borrowing, because it is
the one thing that cannot be copied: `&h` lends the handle for the length of a call
without moving it, and a function that takes `&File` can read and write the handle while
the caller keeps owning it.

**A borrow is an argument, and its lifetime is the call.** `f(&h)` and `f(&mut h)` are
the two forms: a shared borrow, which several arguments of one call may take, and an
exclusive borrow, which one call may take and which no other borrow of the same handle
may sit beside. `f(&mut h, &h)` is refused, because the exclusive borrow promises that
nothing else is reading; `f(&h, &h)` is allowed, because two reads promise nothing. The
borrow ends where the call does, so nothing has to be written down: YEV-MEM-04 asks the
compiler to infer lifetimes, and here there is one lifetime to infer, the call the
borrow is passed to.

**What that refuses, and why it is not a gap.** A borrow cannot be bound to a name, put
in a container, returned, stored in a field, or captured by an anonymous function: each
of those would need a lifetime longer than the call, and there is no second lifetime to
give it. Those are refusals (`YEV3102`), not a missing feature: a borrow that outlived
its call would be a reference to a handle whose owner has released it, which is the use
after release this phase exists to make impossible. The phase that adds a reference with
a named lifetime is the phase that adds the second lifetime; until then the compiler
says so instead of guessing.

### `unsafe`

YEV reserves the word `unsafe` and has no construct that uses it: a YEV program in this
bootstrap holds no pointer, so there is nothing for an unsafe block to reach and no safe
alternative to weigh. A keyword that changed nothing would be the `sealed` mistake
again, so it is not accepted as one, and `YEV-MEM-09` has no program-level case to
satisfy yet.

The rule still has a subject, which is the compiler's own Rust: every `unsafe` construct
in `compiler/src` carries a `// SAFETY:` line saying what it relies on, and
`compiler/tests/unsafe_justification.rs` fails when one does not. That test is the
placeholder `YEV-MEM-09` keeps until the phase that gives YEV a foreign-function
boundary and, with it, a place where a program's own unsafe block means something.

**What the tests prove.** A conformance case writes text inside a scope and reads the
file after that scope has ended, so the text is there only if the release flushed it. A
second case opens handles in a function that leaves through `return` and through a
`break`, and the count of open handles the interpreter keeps is zero when the program
ends. That count is a property of the runtime rather than of one program's output, so
`compiler/tests/resources.rs` holds it.

This part is Phase 5 in [../ROADMAP.md](../../ROADMAP.md).
