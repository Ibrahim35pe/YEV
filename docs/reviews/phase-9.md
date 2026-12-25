# Phase 9: concurrency — delivered

Accepted head `9aa2fdd`, tree `11ba37b7`. The phase closed with `0c0b48b` (tree `4c4e7dbd`), the
determinism sweep and this record, and the evidence file was regenerated on top of it in
`9aa2fdd`.

The record of what the phase delivers is the evidence file
[`phase-9-evidence.md`](phase-9-evidence.md), one row per requirement with the command that
checks it and what the command printed, generated at the tree named in its own preamble. This
file says what the phase built, what moved out of it, and what the acceptance rests on. It does
not give a verdict: that is the reviewer's.

## What the phase built

Part [13](../../docs/spec/13-concurrency.md) §13.4 as the subset the phase states:

- the queue: one thread, tasks spawned onto it and resumed in order, `spawn<T>(f: () -> T) ->
  Task<T>`, `join` answering the value a body returned, and `YEV4060` for a queue whose tasks
  wait for one another;
- `cancel`, which skips a task that has not started, and a checkpoint, so a running task stops
  between its statements and answers nothing (`YEV4064`);
- statement-level `await`, which suspends a task body and lets the queue carry on, with its
  refusals for a bigger statement (`YEV4061`), a called function (`YEV4062`), a `defer` block
  (`YEV4063`) and the program's own statements (`YEV4058`);
- a task's result and `Task<T>`, with the type written on a binding and on a parameter;
- the boundary rule: a `File` does not cross into a task or out of one (`YEV3096`, `YEV3095`,
  `YEV4066`), including as the payload of an `Option` or a `Result`, and a task may open a file
  of its own;
- a failure inside a task naming that task and the task that spawned it, and the task tree in
  `YEV4060`'s message;
- `TaskGroup`: `group`, `spawn_in`, `join_group`, `cancel_group` and `group_live`, with the group
  refused where it would leave the scope that owns it (`YEV3137`) and refused when a task body
  reads the program's group (`YEV4068`);
- a parent that does not finish before the tasks it spawned (§13.4.8), which is what makes
  "a task MUST be inside a parent scope" true of the build.

## What moved out

`async`, `Actor`, `Channel` and `Stream` are Phase 9B, and so are `sleep` and `withTimeout`.
Each of them is a wait that starts inside something a task's state does not hold: a call's frame
or a loop's position. Building them on this evaluator would produce programs that look
concurrent and run in one fixed order, which is the one thing this part refuses to do. §13.4.9
states the reason and what has to exist first.

## The acceptance items

1. A task created outside a parent scope is rejected. The build has no way to write one: every
   task is spawned by a task or by the program, and §13.4.8 makes the spawning task's scope last
   until the child ends.
2. A type that is not `Sendable` crossing a task boundary is rejected. `YEV3096`, `YEV3095` and
   `YEV4066` for a resource, and `YEV3137` and `YEV4068` for a group.
3. A cancelled task group leaves no running child, proven by a test that counts live tasks:
   `a_project_cancels_a_group_and_drains_it` cancels a group, drains it with `join_group`, and
   asserts `group_live(g) == 0` inside the program.
4. A race-detection run over the concurrency suite reports nothing. One thread means a race
   detector has nothing to detect, so the item means what it can mean here: every case program
   that prints produces the same output on a second run
   (`every_program_that_runs_produces_the_same_output_twice`). A case that failed that sweep
   would be a defect in the queue, not in the sweep.

## The numbers

Reported at the head named above: 238 tests across 17 targets, 390 conformance case programs,
and the evidence file at 53 rows. The reviewer re-runs the full suite at the head it is given
before giving a verdict, and the acceptance rests on that run rather than on this file.
