# Decision: reclaiming the arena at a function's return

Status: decided. The unit below is chosen and scheduled (stage 21, after the vocabulary freeze); the
alternatives are rejected or deferred with their costs kept. Nothing is built. Tree: `d0e6733`
(tree `d25e2ff`); every number was measured on that content, in a scratch worktree, with the tree
untouched.

## What this answers

The walk lowers the compiler's own source and needs 805,996,868 bytes of arena to do it (138 KB of
input), and it holds about 2 MB at exit. Nothing is freed: `yev_alloc` only bumps `yev_heap`
(`compiler/src/native.rs:4986`). A bigger arena is closed as an option: 1.5 GiB links, 2 GiB fails
with a relocation overflow, so the ceiling is about 2.5x the current need against a cost that is
roughly linear in the work done.

So the question is whether the arena can be given back. This document is the design for one answer:
reclaim at a function's return.

## The decision

**Chosen: (a1), reclaiming the arena at a function's return.** It is scheduled, not pending: stage
21, after the vocabulary freeze. The order is not caution for its own sake. A reclaim needs
inter-procedural knowledge of what a return carries, and every escape route proven absent once for
the language, and the language is still moving: on the night this was written, a field of a declared
list type was refused, a function returning a struct was refused, and a library could not be two
files. Building the reclaim against a language that cannot yet express a struct return or a two-file
library would mean building it twice.

**Rejected for good: a bigger or growable arena.** 1.5 GiB links and 2 GiB fails on a relocation
overflow, so the ceiling is about 2.5x the current need, against a cost that is roughly linear in
the work done. The next doubling of the compiler's own source would spend it.

**Rejected for now, with their costs kept:** (a2) per-iteration reclaim of the walk's outer loop,
which would return nearly the same for this one program and is much cheaper to build, but is a rule
about a program rather than about the language; (a3) reference counting, whose cost lands on the
hottest path; (a4) precise mark and sweep, which is a subsystem rather than a patch.

**Approved on its own merits: (b)**, the twenty-one line-building sites in
`bootstrap/lower/lower.yev`, as a small stage-16 item. It changes one program's source with no
backend risk and returns roughly 40% of today's need. The 460 MB is an estimate, not a measurement.

## 1. The unit, and the argument for it

**The unit is the call frame.** At a function's return, every byte the frame allocated is dead
except the value it returns, so the heap can go back to where the frame found it, keeping only that
value.

The argument is the language's own: a list and a text are values. Passing one to a call copies it,
`push` answers a new one, and a return copies out. Nothing in the language hands out a reference to
storage, so there is no aliasing between frames to reason about, and the frame boundary is the only
place where a whole region's liveness ends at a single instruction the compiler emits.

The frame is also the unit the backend already has. The emitter writes one prologue and one
epilogue per function (`native.rs:1420`, `native.rs:1569`), and every return reaches the same
epilogue label, so there is exactly one place per function where a reclaim could happen and one
value in `%rax` to keep.

### The counterexamples, and what the rule must say about each

- **A returned list that aliases an argument.** `fn f(xs) { return xs; }` returns storage the caller
  owns. The rule must free the range `[frame_start, heap)` only, and must not touch a value that
  lies outside it. A copy-out that fires only when the returned value is inside the frame's own
  range is correct here and is a no-op otherwise.
- **A returned value that is part of a larger frame allocation.** If the returned list is a suffix
  of one the frame built, freeing the rest while keeping the suffix means copying the kept part down
  to the frame's base and resetting the heap above it. The run's length is in its header, so the
  copy is mechanical, but it is a copy that the current emitter never makes.
- **A value stored into something that outlives the frame.** If a function can assign to a
  module-level name, or push into a list it does not own (it cannot: `push` copies), or hand a
  value to a spawned task, that value escapes without being returned. Each of these has to be
  either forbidden by the rule or handled explicitly.
- **A closure or anonymous function that captures.** If capture copies, nothing escapes and the
  rule is unaffected. If capture is by reference, the frame cannot be reclaimed while the closure
  lives, and the rule has to see the capture.
- **A file handle.** A `File` is not arena storage; releasing it is a separate question and a
  reclaimed frame must still release what it opened.
- **Recursion.** Frames nest and the reclaim is last-in-first-out, which is the same discipline the
  machine stack already enforces. The walk's own maximum depth is 34 (measured, §3), so a reclaim
  stack of a few hundred entries is enough for it, though the rule must not assume a bound.
- **The accumulator that grows inside one frame.** The walk's output list grows in `lower`'s own
  frame for the whole run, so a per-frame reclaim cannot help there. That is the residual 25.5 MB in
  §3, and it is why the answer is not 2 MB.

## 2. What the tree already proves, and what it would need

`compiler/src/unique.rs` answers one question: whether the list a `push` was handed is owned by that
`push` alone, so it can grow where it is. It proves, for one name in one function:

- every assignment to the name is `name = push(name, ...)`, and
- every read is either the list argument of one of those assignments, or comes after the last
  assignment, so no read can see the list between two grows.

It is dominance-shaped, intra-procedural, and it declines on escape: a read that passes the list to
a call disqualifies the name, because a list is a value and the callee gets a copy. It changes no
instruction itself; `lower.rs:3817` decides the spans and `native.rs:2841` acts on them.

(One stale sentence, worth fixing on its own: `unique.rs:11-12` still says "it changes no
instruction and nothing calls it yet". Both halves are now false.)

What a frame reclaim needs that this analysis does not give:

- **A property about a frame, not a name.** The rule above is per-name and per-function; the reclaim
  needs "no allocation made in this frame is reachable after its return, except the returned value".
- **Inter-procedural knowledge of the return.** Whether a value escapes through a return is a fact
  about the callee, and `unique.rs` looks at calls only to decline.
- **The other escape routes.** Module-level assignment, task spawn, and closure capture. If any of
  them can carry a value out of a frame, the rule must see it; if none can, the rule must prove that
  once, for the language, and the proof belongs in the spec next to §16.5.
- **The extent of the returned value.** The copy-out needs the run's length, which is in its header,
  so this is the easy part.

## 3. What it costs, measured

Method: a scratch build of the emitter at this tree with (i) counters inside `yev_alloc` (total
bytes, calls, largest, five size classes) and (ii) a `call yev_trace_enter` in the prologue and a
`call yev_trace_exit` at the single epilogue label, which record the heap at each frame's entry and
add the frame's own allocations to a running total when it returns. The shadow is `heap -
reclaimed`; its peak is the arena a reclaiming run would need. The return value is counted as free,
so the peak below is a lower bound. The accounting closes: the reclaimed total came to
805,996,868, exactly the total allocated, which is what it must be if every allocation belongs to
some frame.

On the full walk (62 of 62 functions lowered, 14,527 output lines):

| quantity | value |
| --- | --- |
| total allocated | 805,996,868 bytes |
| live at exit | about 2 MB (the output list and the three input texts) |
| frames entered | 27,632,176 |
| deepest call chain | 34 |
| **peak under per-frame reclaim** | **26,725,770 bytes (25.5 MB)** |

So a per-frame reclaim would return 779 MB of the 806 MB, 96.7% of the arena. What remains is
`main`'s own frame (the output list growing in place, 207 MB of copies avoided but the list itself
still there) plus the deepest live chain. It does not include the copy-out of the returned value,
which the walk's own shape keeps small: its largest return is the output list, 14,527 entries, about
232 KB of list and 560 KB of text.

The number that matters for the decision: 25.5 MB is still above the 8 MiB default arena, so
reclaiming alone does not let the walk run at the default. It would run at 32 MB, which is 4x the
default and 1/25th of today's need.

## 4. The risk, and what would catch it

The failure mode is a reclaimed value that was still live: the next allocation overwrites it, and
the program answers wrongly or crashes. It is silent, and it is silent in proportion to how rarely
the escaping path is taken, which is the worst shape a defect can have.

What catches it, in order of cost:

- **The self-host gate.** 62 of 62 functions compared against the reference lowering, byte for byte.
  A reclaimed value that was live shows up as a wrong form almost immediately, because every
  function is compared.
- **The suite.** 862 tests passed over 69 result lines in one unfiltered run at `d0e6733` (tree
  `d25e2ff`). The landing gate reports 861 for the same tree because it runs one `tests/doc.rs` case,
  `two_runs_of_the_command_over_the_repository_write_the_same_tree`, in its own doc-alone stage; with
  that case skipped the same run answers 861 over the same 69 result lines. Run once with the reclaim
  on.
- **A differential harness.** Build and run every case twice, with and without the reclaim, and
  compare the output. This is the cheapest guard that is not a coincidence, and it is a build flag
  and a loop over the suite, not a new subsystem.
- **Poison.** Fill reclaimed bytes with a pattern and check at exit that no live slot points into
  reclaimed space. The emitter knows the type of every slot in every live frame, so the scan is
  writable; it is the smallest useful piece of a collector's verifier, and it catches the escape
  that the differential harness misses because both builds happen to agree.

Because a false "does not escape" is silent, the rule should start narrow: frames that return a
value the emitter can copy out, no spawned tasks, no closure capture, and every other frame left
unreclaimed. Widening it should be driven by the poison and the differential runs, not by argument.

## 5. The other readings of (a)

- **(a1) per-frame reclaim, as described.** 806 MB to 25.5 MB measured. Cost: the escape rule, the
  copy-out in the epilogue, a reclaim stack in the runtime, and the guards in §4. This is the
  version whose benefit is measured.
- **(a2) per-iteration reclaim of the walk's outer loop.** The loop's accumulator survives, the
  temporaries of each lowered function do not. Nearly all of the 96.7% is of this kind, so the
  benefit is close to (a1) for this program, and it is much cheaper to build: a heap reset at the
  top of a loop body, with the accumulator and the loop's own state kept. What it is not is a
  language rule; it is a rule about one program, and it would not help any other program that
  allocates in a loop.
- **(a3) reference counting.** Every run already carries 16 bytes before its handle. Counting means
  an increment on every copy (every push, every pass, every return) and a decrement at every
  overwrite, which puts the cost exactly on the path that is already hot, and it still needs the
  escape rule to know where the decrements go. It buys the same memory as (a1) for more time.
- **(a4) precise mark and sweep.** The emitter knows the slot map of every frame and already emits
  it for the debugger, so the roots are knowable. The cost is a collector in the runtime, a write
  barrier on every store, and a pause proportional to live data. It is a subsystem, not a patch, and
  it is worth doing only if (a1) and (b) turn out not to be enough.
- **(a5) stream the output instead of collecting it.** The walk prints each line as it is produced
  and keeps no list. That removes the whole-list copies (the 26% class) and the accumulator, but it
  changes the walk's interface, and it does nothing about the small-object traffic.

## 6. Where (b) sits

(b) is the walk's own line building: every line it emits is assembled by five to eight text
concatenations in `bootstrap/lower/lower.yev`, and each concatenation allocates a fresh run. The
class under 256 bytes is 342 MB of the 806 MB, 42%, spread over about ten million allocations. I
attribute that class to the walk's text handling by its size and by the code, not by a per-site
count: the allocation count per output line is 711, which is more than line building alone can
explain, so the class also holds the splitting and scanning the walk does on its input.

On its own merits it is worth doing: it is a change to one program's source with no backend risk,
it is measurable the same day with the counters and the arena boundary, and it buys back roughly
40% of today's need, taking the walk to about 460 MB. What it does not do is change the shape: the
allocation is still never reclaimed, and it is still linear in the work done.

So (b) does not replace (a), and (a) does not replace (b): (b) removes the largest block of
small-object traffic, and (a1) removes everything the frames can give back. Together the walk would
sit at roughly the 25.5 MB of §3 minus whatever (b) removes from it, which is the first combination
that might fit an arena close to the default rather than one 25 times larger.

## What was not measured

- The peak in §3 is a lower bound: the returned value is counted as free, and the copy-out it would
  need is not in it. The gap is bounded by the size of the largest returned value, about 800 KB for
  the walk, but it was not measured directly.
- The attribution of the sub-256-byte class in §6 is by size and by reading, not by a per-call-site
  count.
- (a2)'s benefit is inferred from (a1)'s, not measured on its own.

## How to reproduce

A scratch worktree at this tree, counters added to `yev_alloc` and the two trace hooks added at the
prologue and the epilogue label, then `yev build --arena-bytes 1610612736 --count-pushes` on the
walk the gate produces. The counters print at exit. The gate itself is unchanged:
`bash tools/selfhost/gate.sh bootstrap/lower/lower.yev bootstrap/lower/lower.yev /tmp/g13` gives 62
of 62 with 0 diff lines at 1.5 GiB.
