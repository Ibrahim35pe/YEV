# Stage 16 item: build each lowered line by appending, not by concatenating

A small item for the builder, to take at a natural pause. It changes
`bootstrap/lower/lower.yev` only, touches no backend code, and is measurable the same day.

## What

Twenty-one sites in `bootstrap/lower/lower.yev` build a line in one expression:

```
let line: String = "    v" + int_text(value) + " const " + kind + " " + payload + " " + span_text(start, end) + "\n";
```

That is five to seven concatenations, and every one of them allocates a fresh run in the arena,
because the intermediate texts are unnamed: nothing can grow in place when the value being grown
has no name. The in-place rule in `compiler/src/unique.rs` is written for `name = name + ...`, and
none of these sites has that shape.

The rewrite is the shape the rule's own test pins
(`a_text_accumulator_read_only_when_finished_appends_in_place`): bind the line once, append each
part to it, and use it once when it is finished.

```
var line: String = "";
line = line + "    v";
line = line + int_text(value);
line = line + " const ";
line = line + kind;
line = line + " ";
line = line + payload;
line = line + " ";
line = line + span_text(start, end);
line = line + "\n";
```

Every assignment is `line = line + ...` and the only reads are those assignments and the one use
after the last of them, so the rule answers every append after the first as in place: one
allocation per line instead of six.

## Why it is worth doing

Measured on `d0e6733` (tree `d25e2ff`), the walk lowering its own source:

- 805,996,868 bytes allocated to lower 138 KB of input, over 10,325,137 allocations.
- 342,398,315 of those bytes, 42%, are in allocations under 256 bytes.
- the counters say 202,038 text copies and 12,433 text grows.

The sub-256-byte class is the walk's small-object traffic, and the per-line concatenations are a
large part of it. This change does not touch the allocator and does not change the shape of the
cost, but it removes the largest block of it: the estimate is that the walk's arena need falls
from 806 MB to roughly 460 MB. The estimate is not a measurement; the measurement is below.

## How to prove it

Two numbers, both from the tree, both before and after:

1. **The counters.** `yev build --arena-bytes 1610612736 --count-pushes <walk>` and run it; the last
   five lines of output are `push_in_place`, `push_copy`, `push_unique_copy`, `text_copies`,
   `text_grows`. Today: 7,508,499 / 258,535 / 246,131 / 202,038 / 12,433. `text_copies` must fall
   and `text_grows` must rise, and the total allocation must fall with them.
2. **The arena boundary.** Bisect `--arena-bytes` until the run stops stopping: today 805,306,368
   faults with `YEV5029` and 806,354,944 finishes, and the true minimum is the total allocated,
   805,996,868. After the change the same bisection gives the new minimum, and that number is the
   claim.

## What must not change

- The gate: `bash tools/selfhost/gate.sh bootstrap/lower/lower.yev bootstrap/lower/lower.yev DIR`
  must still report 62 of 62 identical with 0 total diff lines at 1.5 GiB.
- The output must be byte-identical to before: keep `DIR/gate.out` from both runs and compare them
  with `cmp`. A line that gains or loses one space is a failure even though the gate's comparison
  might still match it, so compare the bytes, not the diff count.
- The suite green.

## Notes

- `int_text(value)` and `span_text(start, end)` allocate on their own and are not part of this
  change; the win is the concatenations.
- Start the accumulator from `""`, not from the first part. A `var` bound from another name is a
  copy for its first append (`unique.rs`'s `a_text_bound_from_another_name_grows_from_the_second_append`),
  and starting from a literal is the shape with no such question in it.
- The remaining `= ... + ...` sites outside these twenty-one lines are mostly small joins; take the
  twenty-one first and re-measure before going further.
