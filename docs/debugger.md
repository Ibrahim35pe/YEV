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

## A watchpoint, and stepping

A watchpoint names a **variable**, and stops the run at the first statement boundary where the value
bound to that name differs from the value it last held. It is a watch on the name the program would
read, so a shadowed name is watched where it is in scope. A watchpoint is therefore not "the line that
assigns it": a loop that runs three times without touching the watched name stops nothing, and the one
assignment to it stops once, at the boundary after the assignment has run.

Two cases look like misses and neither is:

- **A name that leaves scope is not a change, and the value it last held is kept.** A parameter of
  `f(1)` and then `f(2)` is one name with two values, so the watch stops at the second call: forgetting
  the value when the scope closed would report `never changed` for a value that did change.
- **A watch on a collection watches the value bound to the name.** `push` answers a new list and leaves
  the old one untouched, because a list is a value (part 07 §7.2). So `xs = push(xs, 2)` is a change and
  stops, and a bare `push(xs, 2)` is not a change at all - it changes nothing, and a watch that stays
  silent there agrees with the program rather than missing something.

Stepping is `--step <count>`, and it means two things depending on what else was asked for:

- **With no breakpoint and no watchpoint, the run steps from its first statement.** `--step 99` on a
  two-statement program stops twice and ends, which is what a person means by asking to step through
  it. A count that runs past the end of the run stops at the end and the run ends normally: no message,
  because nothing went wrong.
- **With a breakpoint or a watchpoint, stepping begins after the first stop they make**, because a step
  from the start of the run would be a stop nobody asked for.

Any stop that is not a step - a breakpoint or a watchpoint - sets the count again and does not consume
one of them: a breakpoint on line 3 with `--step 2` gives stops at 3, then 4, then 5. Every statement
the run reaches is a boundary already, so a step needs no mechanism of its own.

## The stack at a stop

The stack is a list of frames, outermost first: the top level, then each call in progress, and each
frame shows the names bound in it and no other frame's. The interpreter keeps one stack of scopes, so
what makes a frame a frame is the boundary the call recorded when it began — the scopes from that
boundary up to the next frame's are the call's own. A stack that showed every name in every frame would
be the names in scope, not the names in a frame, and the test that separates the two is what holds the
boundary.

Every way a call can begin is a frame of its own, and each has a test, because a stack that is right
for ordinary calls and wrong for the others is the failure that hides: a **closure** gets a frame named
`an anonymous function` whose first scope is the one its parameters are bound in, and **each task whose
statements are running** gets a frame of its own, holding the task's own names. A task spawned inside a
task drains the queue while the outer task is still running, so both are frames: the program, then
`outer` with its names, then `inner` with its. The frames of whatever drained the queue to reach the
task are not the task's calls, so they are set aside while it runs.

## What holds it

`compiler/tests/debugger.rs`. Seven rules, and each is a way a debugger lies:

1. **A stop's read agrees with the program's own output.** The program prints the same name on the
   line the breakpoint is on, and the debugger's read has to be that line. The debugger cannot satisfy
   this by agreeing with itself.
2. **The program's output is byte for byte what the same program writes with nothing watching.** A
   debugger that swallowed the statement it stopped on, ran it twice, or wrote its own trace into the
   program's output is red rather than merely different. The trace goes to the debugger's own writer,
   never to the program's.
3. **A shadowed name reads as the program would read it**: `var x = 1;` then an inner block with
   `var x = 2;`, a stop inside it, and the answer is 2.
4. **A stopped statement runs exactly once**, and a breakpoint on a line **in a loop's body** stops on
   every turn of the loop. A breakpoint on a loop's header stops once: the header is a statement
   entered once, and the turns are the body's statements.
5. **A frame shows its own names and no other frame's**, for every way a call begins: an ordinary
   nested call, a closure and a task. The program calls `inner` from `outer`, each binds a name of its
   own, and the stop inside `inner` shows `a` in `inner`'s frame and `c` in `outer`'s; the closure's
   parameter is in the closure's frame and not the caller's; the task's local is in the task's frame
   and not the top level's.
6. **A watchpoint stops on a change and not on a line that ran.** The watched name is untouched by a
   loop that runs three times and assigned once: one stop, on the boundary after the assignment. A name
   that leaves scope and comes back with another value is a change, and a collection whose value is
   replaced is one too.
7. **A step stops once per statement and then stops stepping.** The count is exhausted: a run that
   stepped two statements from a breakpoint stops on the two that follow and not on the third, and a
   step count with nothing else to stop it stops from the first statement of the run.

Watched failing, each alone: deciding the stop on the statement's *end* line is red on two tests; reading
names from the outermost scope first is red on the shadowing test alone; skipping the stopped statement
is red on all four, because the output differs; reporting a line with no statement as one that never ran
is red on the test that asks for both; and taking the observer out and never putting it back is red on
all four, because no stop happens at all. On the increment that added the stack, watchpoints and
stepping, each of the three new rules was watched failing on its own: giving every frame every scope is
red on the frame test alone; a watchpoint that stops at every boundary where the name is in scope is red
on the watchpoint test alone; and a step that never exhausts its count is red on the stepping test
alone. Four more, each alone, on the round that fixed the two push sites and the watchpoint's memory:
putting the closure's base after its parameter scope is red on the closure frame test; dropping the
task's frame from the stack is red on the task frame test; forgetting a name's value when it leaves
scope is red on the re-entered-parameter test; and a step count that begins inert is red on the
step-alone test.

## The command, and what state this is

`yev debug <file> [--break <line>]... [--print <name>]... [--watch <name>]... [--step <count>]
[--tasks] [--script <file|->]` runs the program and prints the
stops to standard error; the program's own output goes to standard output and is byte for byte what
the same program writes without a debugger. At the end it reports what each breakpoint answered, in the
order they were given, and exits 0 when the run completed — a breakpoint that never stopped is
reported, not treated as an error in the program.

The first commit of this unit was the library and its tests, and the command came in the second. That
order is worth stating rather than leaving to the log: until the second commit, the phase's acceptance
sentence — a program debugged end to end — was held by a test harness, and a person had no `yev debug`
to run. It is held by both now.

The `Stop` a callback receives carries the line and column, the calls in progress, the names in scope
and the task table — and nothing else. Anything a callback was offered and nothing read is gone rather
than left as surface on a public trait.

## A script, read at the stops

`--script <file|->` reads the commands from a file, or from standard input, and gives one at each
stop. The first stop is the program's first statement, because a command can only be given where the
run is stopped; from there the script says what the flags say:

| command | what it does |
| --- | --- |
| `break <line>` | sets a breakpoint, as `--break` does |
| `delete <index>` | removes the breakpoint the report would number `<index>` |
| `watch <name>` | watches a name, as `--watch` does |
| `print <name>` | reads a name at this stop, as `--print` does |
| `stack` | prints the frames and the names each owns |
| `tasks` | prints the task tree |
| `step <count>` | runs that many statements |
| `continue` | runs on to the next stop |
| `quit` | ends the run there |

Blank lines and lines beginning with `#` are skipped. A command the loop does not know is reported and the run goes on: the next line of the script is read
at the next stop. When the script runs out the run continues to completion, and the report is the same
report the flags produce.

The loop is the same four things the flags already were — the stop, the read, the step and the watch —
driven by commands read between stops. There is no second debugger behind `--script`: a command sets
the same breakpoint list, the same watch list and the same step count the flags set, so the two ways
into the run cannot drift into two behaviors. The tests are what holds that: the scripted run's
program output is byte for byte the plain run's, and the breakpoint it sets from the script stops on
every turn of a loop. The piped form is held by its own test, because it is the form a person uses:
with `-` made to fall through to a file named `-`, that test is the one that goes red.

## The guard, and what it does and does not hold

The observer is taken out of the interpreter's field while its own callback runs, and put back by a
guard when the callback returns. That is held: with the guard's drop made to do nothing, six of the
seven tests go red, because the flag that says "a stop is in progress" is never cleared and the next
statement in the same run refuses to stop.

A debugger that starts another run from inside its own stop is refused, on the thread that asks for the
run, before the run's own thread exists; the test requires the sentence it panics with, and removing
the refusal reddens that test alone.

The *unwind* half of the guard — that the flag is put back when a callback panics rather than returns —
is held by nothing, because on this path there is nothing there to hold. `on_a_run_stack` always
spawns, so the run thread owns both the interpreter and the flag that says a stop is in progress, and a
panicking callback takes that thread with it: the state dies with the panic, and no later run can
inherit it. The test here is named for what it does hold, which is narrower: a panic in a stop reaches
the caller instead of being swallowed, and the process still works afterwards.

That holds only while every run has a thread of its own. If an inline path is ever added — a run on
the caller's thread — the flag becomes state that outlives a panicking callback, the unwind half
becomes observable, and its absence would be silent: the next run on that thread would be refused as
re-entrant, with no test to say so.

## What it does not do yet

The native debugger (row 14B). Ownership and resource display is row 14B
too, and not because it is unbuilt: ownership and resources are properties of the machine YDI
describes — slots, regions, the task table — so a display built on the interpreter would be a display
of something the program does not have. The task tree shown at a
stop is the run's own table — which task made which, and which have ended — not YDI's `task` lines,
which name spawn sites and carry no parent because a site is not an instance.

## The native debugger: a cooperative trap

A debug build can carry a trap on a line. `yev build <file> --profile debug --break <line>...` writes a `call`
to a runtime hook before the first instruction of each of those lines, so the program stops where the line
begins, prints the stop on standard error, and continues. Nothing else about the program changes: the same
output, the same exit status, and a build with no `--break` writes the object it wrote before.

The mechanism is a cooperative trap and not `ptrace`. A trap is a call inserted into code that did not expect
one, so the hook has to leave the machine exactly as it found it, and three things are saved and restored:

- the flags, with `lahf` before the first push and `sahf` after the last pop, because the instruction after a
  trap may be a conditional jump reading flags set before it
- every register the hook touches, because the emitter keeps values in registers as well as in the frame
- the stack's alignment: at a trap point `%rsp` is 16-byte aligned, so inside the hook it is off by the return
  address the call pushed, and the hook's nine pushes are an odd count that leaves it aligned again at the call
  that writes the stop

The program's own data is never in the way: every local is `%rbp`-relative inside the frame the prologue
reserves, so the return address lands below the frame where nothing of the program's lives. The one place that
could change is a `push` the emitter writes inside a body to spill a value across a call; those are paired
within the line they belong to, and a trap is written at the start of a line.

A line that carries no instruction is refused rather than accepted and never reached: it is a blank line, a
comment, or a declaration that compiles to nothing, and a breakpoint that would never fire is the defect this
mechanism exists to avoid. A release build carries no line table, so `--break` without `--profile debug` is
refused too.

A breakpoint inside a spawned task stops in that task's frame: a task is a frame on the same stack, and the
trap is a call, so nothing has to know which task it is in.

## Watchpoints

`--watch <name>` stops when the value the name holds changes, not when the line that assigns it runs. The
check is written after every instruction that stores to a slot the name is bound to, and the rule has three
cases: a slot the program has not written stops the run whatever the value, a store of a different value
stops it, and a store of the value the name already holds does not.

What a watchpoint means in this record is worth stating, because a reader who knows other debuggers will
assume a memory address: it watches **every binding of the name**. YDI carries one `variable` line per
binding, so `var n = 0;` and `n = n + 1;` inside a loop are several slots and the watch follows all of them.
A loop of three passes that changes the value three times stops four times: once for the first store, which
writes `0`, and once for each change. A loop that assigns the same value on every pass stops twice, the first
store and the first `5`, and then nothing.

A value the allocator keeps in a register has no slot to check, so a name whose every binding is one of those
is refused at build time, by name, rather than built and left to never fire: a watchpoint that quietly stops
nowhere is worse than no watchpoint. Where some bindings reach the frame and some do not, the ones in the frame
are watched and the register ones are not.

## Stepping

`--step` on a build asks for a trap on every line the module carries, so the program prints a stop for each
line it reaches and runs to its end: a resume is a return, and nothing about the program changes except what
it writes to standard error. A stop is a line reached and not a line in the source, so a loop's line appears
once per iteration, and a long loop prints a long list. That is the mechanism working, not a defect, and a
person reading it should expect the list to be as long as the run.

The object grows with the number of stops: every line carries a call and a hook of its own. Measured on the
corpus's largest case, `float_arithmetic_and_comparisons.yev` (56 lines), a debug build's object is 42,120 bytes
and the same build with `--step` is 56,128 bytes: about a third larger, and the assembly text grows from 86,248
to 119,222 bytes. A step build of a program with a thousand lines would be a few times that, which is a size
worth knowing about and not a reason to change the mechanism.

## What a stop prints

The line and the function, then every name in scope with its value:

```
stop at line 2 in add
    a = 2
    b = 3
    total = not yet bound at this line
```

A value is rendered for an integer, a boolean and a string. A type the hook cannot render is printed as its type,
`<Point>`, because a guess at a value is worse than the type. Two states are printed as themselves, so that a
name missing from the list can never be mistaken for a name with a wrong value:

- `not yet bound at this line` - the name is in a scope that covers the stop, and the instruction that defines
  its value has not run. A name declared below the stop is printed rather than left out.
- `kept in a register, not in the frame` - the allocator kept the value out of the frame, so there is no word to
  read. The record says so; the hook does not read a word that belongs to something else. It happens for a
  constant bound on one line and read on the next, because the emitter keeps a constant in `%r11` from its
  definition to its one use: `let a = 1;` and then `print(a + 2);` with a stop on the second line prints
  `a = kept in a register, not in the frame`.

A name bound by copying a value that already exists (`let after = at;`) is not printed above its own `let`: the
record carries the source line the binding is written on, and the stop reads that rather than the slot of the
value the name was given, which was made on an earlier line. A stop above prints `after = not yet bound at this
line`, and a stop below prints its value.

Ownership display is built, and it is one word rather than a second bookkeeping. The back end compiles a handle:
`open`, `create`, `read_text` and `write_text` reach a file the way the interpreter does, the scope that opened a
handle closes it when the scope ends, and a name whose handle moved is written as no longer holding it. A stop
reads that word and prints `File (owned)` for a descriptor and `File (moved)` for the -1 a move writes, as in
this program stopped inside the block:

```
stop at line 4 in main
    out = File (moved)
    inner = File (owned)
```

There is no `released` to print, and that is a fact about stops rather than a gap: a released handle belongs to a
scope that has ended, so no name for it is in scope at any stop. The stop's own line is the answer, which is why
the record needs nothing more than the word the release already writes.

Its one honest limit: breakpoints are chosen at build time, so there is no attaching to a running process.
