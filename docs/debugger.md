# The debugger

Part [23](../spec/23-testing-debugging-and-performance.md) §23.3 asks for a debugger, and the phase's
acceptance sentence is: "A program is debugged end to end: a breakpoint stops it, a variable is read, a
task tree is displayed, and the run continues to completion."

## What it debugs, said plainly

It debugs the **interpreter**, and it does not inspect a stopped native program. That is not a
stopgap. `tests/round_trip.rs` compares the interpreter's answer against a built binary's for every
corpus case — output, stop message and exit status, over 545 programs — so the engine a breakpoint
stops is the one the native path is held to. A debugger on the interpreter is a debugger on the
reference semantics.

The native debugger is its own row in `ROADMAP.md`. It is the reader YDI's native half — `frame`,
`places`, `at` — is waiting for, and nothing in this debugger reads those: the interpreter keeps names
in scopes and has no frame bytes at all.

## How it stops

`interp::Observer` is a trait with one method, called before every statement runs, with a `Stop`: the
statement, its line and column, the calls in progress, the names in scope, the running task, and the
task table. `interp::run_observed` is the entry point that takes one; `run_in` is unchanged, because
six hundred tests ask for a run and not for a debugger.

The call sits at the top of `exec_stmt`, which is the single dispatch: the program's body, a block, a
loop body, a deferred block and a drained task all go through it, so no construct can run a statement
past a debugger.

A callback, not a `step()` that answers between statements: `exec_stmt` recurses through blocks and
loops, so a `step()` would need that recursion to be suspendable — a coroutine, or the interpreter
rewritten as a state machine. The callback inspects at the stop from inside the run, which is the same
observable behaviour for a debugger whose commands are decided at the stop.

The observer is taken out of the interpreter's field while its own callback runs, because the callback
reads the interpreter's state while the field is borrowed for it. A guard puts it back when the
callback returns and when it unwinds; and a second stop seen while one is being handled is a panic that
says what happened, rather than a stop that is skipped in silence.

## What a breakpoint means

A breakpoint names a **line**. The debugger stops at the first statement on that line that runs. A
breakpoint that does not stop is reported as one of two different things, and they are different to a
person:

- **no statement on that line** — a blank line, a comment, a closing brace: nothing can run there;
- **fired zero times** — the line holds statements and none of them ran.

## What holds it

`compiler/tests/debugger.rs`. Four rules, and each is a way a debugger lies:

1. **A stop's read agrees with the program's own output.** The program prints the same name on the
   line the breakpoint is on, and the debugger's read has to be that line. The debugger cannot satisfy
   this by agreeing with itself.
2. **The program's output is byte for byte what the same program writes with nothing watching.** A
   debugger that swallowed the statement it stopped on, ran it twice, or wrote its own trace into the
   program's output is red rather than merely different. The trace goes to the debugger's own writer,
   never to the program's.
3. **A shadowed name reads as the program would read it**: `var x = 1;` then an inner block with
   `var x = 2;`, a stop inside it, and the answer is 2.
4. **A stopped statement runs exactly once**, and a loop's breakpoint stops on every turn of the loop.

Watched failing, each alone: deciding the stop on the statement's *end* line is red on two tests; reading
names from the outermost scope first is red on the shadowing test alone; skipping the stopped statement
is red on all four, because the output differs; reporting a line with no statement as one that never ran
is red on the test that asks for both; and taking the observer out and never putting it back is red on
all four, because no stop happens at all.

## What it does not do yet

Stepping and watchpoints; a scripted command loop; and the native debugger. The task tree shown at a
stop is the run's own table — which task made which, and which have ended — not YDI's `task` lines,
which name spawn sites and carry no parent because a site is not an instance.
