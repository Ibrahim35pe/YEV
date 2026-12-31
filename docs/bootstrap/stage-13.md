# Phase 13, item (4)'s close: the lowering and the back end in YEV

**The chain's last commit that changes code is `0dcd332`, tree `68d0a7d`. On that tree the walk
lowering its own source is identical 62 of 62, 0 diff lines.** The commits after it change only
`docs/`, so they do not move the tree this number was measured on - a document cannot name its
own tree's hash, because writing the name changes it. If a later commit changes code, this line
moves with it.

Phase 13 is self-hosting: the compiler's own parts written in YEV, held to Stage 0's
output a line at a time. This is the account of what was built, what it measures, and
what each claim rests on. It is written for a reviewer who has been told not to take a
report as evidence, so every number here names the command that produced it and the tree
it was measured on.

## What the stage was for

The fourth item of the phase is the lowering and the back end in YEV. Its target is
`docs/bootstrap/lower.md`: the same YMA text Stage 0 writes, for every function of a
source, compared a line at a time. The stage's number is therefore not "the compiler
runs" but "the walk lowering the compiler's own source writes the same lines as the
reference" - one program, two implementations, one diff.

## The measurement

    tools/selfhost/gate.sh bootstrap/lower/lower.yev bootstrap/lower/lower.yev DIR

with `DIR/window.txt` holding `0` then `62`. The harness produces the tree, the types,
the source text and the reference lowering from that one file in one run, then lowers it
with the walk built from the same file, and compares the two a line at a time.

**identical 62 of 62, 0 diff lines**, measured on the tree the twelve patches produce
(`68d0a7d`, at `0dcd332`), in a detached worktree at the patches' own base, not in a working copy.
94 blocks, no duplicate block ids. The denominator is 62 because the source declares 61
functions and the entry point is the sixty-second - and because the last patch adds a
function to the source, the denominator moved from 61 to 62 in the same patch that moved
the number.

What this does not prove, and the reviewer should hold against it:

- One source. The walk is compared on the compiler's own source and on the fixtures in
  `compiler/tests/selfhost_gate.rs`; a construct neither uses is not measured.
- One machine. The numbers are from this build on this host; `native_arena` failed three
  of four tests twice tonight with a linker relocation error and passed on a later run,
  so a red line from this environment is not automatically a red line in the tree.
- No fixed point. Item (5) - Stage 1 builds the compiler, the result builds it again, the
  two binaries are byte-identical - is not built. This stage compares two lowerings of
  one source, which is a weaker statement than a binary that reproduces itself.

## The patches

Each is one increment, with its case in the patch after it, on base `aa8452f`. The three
documentation patches are not listed as increments. The numbers are the
ones the chain was delivered under; a commit hash is not quoted because applying the chain gives the
commits new ones, and a document that names a hash the tree does not carry is a record that lies.

| Patch | What it changed | The number |
| --- | --- | --- |
| 0289 | The free block number leaving `&&`/`||` is the higher of the join and what the right side left; the join's second `phi` incoming names the block the right side ended in | 1,990 diff lines to 53; red4's duplicate `block 14`/`block 15` gone |
| 0290 | The case: `if (a && (b && c))` followed by another `if` | watched failing on `43d306f`'s walk: `identical 1 of 2`, 37 diff lines |
| 0291 | The case: `if (a || (b || c))`, whose arms are swapped in the form | same, 37 diff lines |
| 0292 | `walk_top` walks the module's statements in source order, not tree order | 60 of 61 to 62 of 62; 53 diff lines to 0 |
| 0293 | The case: statements split around a function | watched failing: `identical 1 of 2`, `main` 5 lines against 9, 14 diff lines |
| 0294 | `open`/`read_text` return the argument's range as the last lowered range, so `release` and the bare `return` carry the path's span | the `open` cut goes from 10 diff lines to 0; the full source stays at 0 |
| 0295 | The case: a handle opened at the top level | watched failing: `release v1 close true 67..94` against the oracle's `72..93` |
| 0297 | The measured instruction table held to the emitter in both directions | 2,105 lines to 2,104; a line no case emits removed |

Records that moved with them, each in the patch whose change moved it: the comment pin
2,643 to 2,649 to 2,659 to 2,662, and `selfhost_gate`'s `declared 60, lowered 61` and
window `0\n61\n` to `declared 61, lowered 62` and `0\n62\n`.

## The four defect families

Four shapes account for every lowering defect this phase found. Each has a case, and
each case was watched failing before the fix - a case that passes on the old tree guards
nothing, which happened three times tonight before it was a rule.

1. **A value replaced at the wrong point.** A name an `if` carries is re-bound between
   the arms, where the reference re-binds it, not at the join. `lower_if`'s
   `for (name, binding) in &before { self.set(..) }` is the rule, read from
   `compiler/src/lower.rs`. The case: `a_name_a_loop_carries_is_declared_where_the_reference_declares_it`.

2. **A search that ran past its statement.** The `Else` an `if` owns is the one at the
   `if`'s own depth inside its own span; a search that takes the first `Else` anywhere
   takes a nested `if`'s. The case: `an_outer_if_does_not_take_a_nested_ifs_else_arm`.

3. **A counter derived from depth instead of reserved.** Block ids are one monotonic
   counter in the reference (`reserve_block`, `compiler/src/lower.rs`), reserved in a
   fixed order per construct. The walk computed them from the nesting depth, which
   matches a counter for the first construct in a function and diverges after that. Two
   constructs at the same depth then share ids: red4, 42 lines, wrote `block 14` and
   `block 15` twice. The cases: `a_short_circuits_right_side_does_not_renumber_the_next_construct`
   and `a_short_circuit_or_with_a_nested_right_side_numbers_like_the_reference`.

4. **A walk that assumed source order the tree does not keep.** The tree groups a module's
   statements by kind: the `let` constants first, then every `Item::Fn`, then the
   statements written after them. `walk_body` started at the first statement and stopped
   at the first function, so `main` ended after three constants - 9 lines against 49.
   The case: `a_modules_statements_are_walked_in_source_order_not_tree_order`.

## The method that found them

Every one of the four was found the same way, and the order matters:

1. **Reduce to a case.** Cut the failing source by line ranges, keeping every
   intermediate cut and its result. 957 lines became 42 (`/workspace`-side notes record
   each cut); the 42-line case reproduced the duplicate ids in 24 blocks and made the
   second site readable in one screen.
2. **Read the reference, do not infer the rule from the fixtures.** Three hypotheses
   inferred from diffs were wrong. `reserve_block` was right, in five lines of Rust, and
   it explained the whole family at once.
3. **State the rule from the source, then patch the rule.** The patch that came from
   `reserve_block` fixed red4 and the 957-line source together; the patches that came
   from fixtures fixed one symptom each.
4. **Watch the case fail.** A case written after the fix must be run against the walk
   before it and seen red. Three of tonight's fixtures passed on the old walk - `&&` is
   left-associative without parentheses, so the right operand opened no blocks and the
   old code was already right - and were not guards at all.

## Two traps that produced false greens

Both are recorded because both produced a claim in this phase that was wrong when it was
made.

1. **A suite claim read from truncated output.** A run whose failures were counted with
   `head -20` hid one: `format`'s comment pin was failing while the part was reported
   green. The failure lines are now counted from `test result` lines with the full log
   written to a file, never read off the top of a stream.

2. **A pin that reads a build-time snapshot.** `format`'s comment count is taken from a
   copy the build makes, so editing a `.yev` file does not move it until the test crate
   rebuilds - a passing pin can be a stale green. Any claim about that pin is only good
   on a build made after the last edit.

3. **A check that only ran one way.** `every_line_the_emitter_writes_is_in_the_measured_table`
   looked the emitter's lines up in the measured table. That catches a line the table has
   never seen and says nothing about a line in the table that no case emits - and one such
   line, `lea yev_arena+8388608(%rip), %rdx`, sat in the committed table for the whole of
   the phase, through every green run. A set check in one direction is a floor, not a
   guard. The reverse check is in 0297 and failed on that line before the table was
   regenerated.

## Corrections to the record

**0287's commit message quotes a baseline that is not its own tree's.** It says "identical 57 of
the 60 declared functions (unchanged), `main` separate at 53, total diff lines 2,093 -> 1,135".
Measured on 0287's own tree, one run, tree and types and source and oracle from that one file:
identical **56 of 61**, total **1,990** - `walk_expr` 175, `walk_if` 855, `walk_statement` 836,
`lower` 71, `main` 53. The same measurement on 0288's tree gives the same numbers, because 0288
adds a test and not a lowering change; a reader who sees the pair equal should read that as the
case being a case.

1,135 is 1,990 minus `walk_if`'s 855: the number quoted had `walk_if` counted as identical, which
it was not. The cause is a baseline measured on a tree that is not the patch's tree - the same
trap as the 2,168 that this phase already corrected once, in the same message. Twice is a pattern
rather than an incident, and the pattern is: **a number is only worth quoting when the tree it was
measured on is the tree the patch produces, generated in the same run as the comparison.**

`walk_if` at 855 is coverage, not regression, for the reason the message already gives for
`walk_expr` and `walk_statement`: the function is now walked past its first nested `if` with an
`else` instead of stopping there. The original message's silence about `walk_if` is what let the
wrong identical count stand - a function that had gone from identical to 855 diff lines was not
mentioned, so nothing in the message contradicted the claim that the identical count had not
moved.

The message itself cannot be edited without rewriting the commit, and a rewrite after landing is
worse than a correction on top. This section is the correction.

## What is owed

- The fixed point, item (5): Stage 1 builds the compiler, the result builds it again, and
  the two binaries are byte-identical. Not built.
- The conformance suite run by the Stage-2 binary, item (6), and the clean rebuild, item
  (7). Not built.
- `ROADMAP.md` row 13 still says the lowering and back end in YEV are not built. That
  sentence is behind the tree. It is owed as one edit citing this phase's verdict, and it
  is deliberately not made before the verdict.
- Paid: that edit is made. Row 13 and the Phase 13 section of `ROADMAP.md` now say the
  lowering and the back end in YEV are built, and name `docs/reviews/phase-13.md` and this
  document for the number. What this document does not close is the phase: items (5) to (7)
  are unbuilt above, which is why the title of this file now says which item closed rather
  than reading as the phase's own close.
