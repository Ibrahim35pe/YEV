# The profiler

`yev profile <file> [--top <n>]` runs a program and reports what its functions cost.

```
$ yev profile examples/hot.yev
function                   calls     total      self    share statements
solve                          1    0.715s    0.715s   100.0%     400004
<top level>                    0    0.000s    0.000s     0.0%          9
report                         3    0.000s    0.000s     0.0%          6
0.715s and 400019 statements in 3 function(s)
```

## What it measures

The numbers are the interpreter's, not the machine's. Time is read at the statement boundary the debugger
already uses, so what this measures is what the interpreter spends running a program. The compiled binary
is not instrumented: the emitter writes no counters, and measuring what the machine spends is a different
change. Read a profile as "which function the interpreter spends its time in", never as a benchmark.

Statement counts are collected beside the times. They cost nothing extra and they do not move with machine
load, which is why they are the number to trust when the times cannot be.

## What the columns are

`calls` is how many times the function was entered. `total` is the time inside it, its callees included;
`self` is the time inside it with its callees left out. `share` is its total as a share of the whole run.
`statements` is how many statements ran while it was the innermost frame.

The run's own top-level statements are reported under `<top level>`, so the rows account for the whole run
rather than for the functions alone.

Rows are sorted by total, longest first, and two functions with the same total are ordered by self time:
where two took the same time, the one that did the work comes first.

## Recursion

Each call is a frame carrying the time it started and the time its callees took. When it returns, its total
is the elapsed time and its self is the total minus its callees', and both are added to the function's
totals, one entry per call. A recursive call is therefore counted as a call like any other, and the parent's
self time is the child's total subtracted once - the time is not counted twice, and it is not lost.

## A run that never finishes

The interpreter's step budget stops a runaway loop with its own diagnostic, so a program that does not finish
ends there: the table is printed for what ran, the diagnostic follows it, and the exit code is 1. There is no
wall-clock timeout, for the same reason the test runner has none - a clock turns a loaded machine into a
different answer.

## A run too short to time

A clock that answers in one-millisecond steps cannot attribute a three-millisecond run: the rows come out a
millisecond each and the shares are the clock's noise wearing a percentage sign, in a table that looks
exactly like a real one. So the profiler measures the clock's resolution when it starts, and a run shorter
than a hundred resolutions or shorter than a millisecond is qualified above the table:

```
note: the run took 0.020ms against a clock that answers in 0.001ms, so the times below are the clock's
noise: the statement counts are the honest number
```

A run is also too short to attribute when it executed fewer than a hundred statements. That floor is a
count and not a duration, so it is the same on every machine: a run that small has too little work in it
for the shares to be the program's, and on a loaded machine the same run can cross the time floor and be
reported as if it meant something. Both floors are asked for, and the count is the one that keeps the
answer the same whatever else is running.

The note above the table names the floor that failed, and only that one, so it never states a cause the run
does not have:

```
note: the run executed 3 statements, fewer than the 100 its shares need before they are the program's, so
the times below are not attributable: the statement counts are the honest number
```

The table is not suppressed. Qualifying it is the point: a reader can still see what ran and how much of it.

## Exit codes and what is not built

Exit 0 when the program ran to completion, 1 when it stopped with a diagnostic, 2 for a usage error.

Not built: instrumentation of the compiled binary, sampling, a call graph, and per-line attribution. The
overhead here is real - a clock read per statement and a frame push per call - so the profile finds the hot
function; it does not time one.
