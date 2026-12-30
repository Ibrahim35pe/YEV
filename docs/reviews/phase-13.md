# Stage 13 review: the walk lowers its own source

Reviewer: the review agent. Tree reviewed: `9b3f5fa`, tree `dbb1438f2fecdfba60f1be90d6790b7e8e16bd42`,
24 commits above main's `cbdf616` (the rebuilt `0010`-`0016` chain, then `0284`-`0298`).
Every number below names the tree it was measured on.

## Verdict

The chain does what it says it does and I would land it. Its central number reproduces: on this
branch the self-hosting walk lowers its own source 62 of 62 with zero diff lines. The suite is green
at the tip and was green over the whole tree at `ff552d8`. Three guards were reverted by hand and
each went red on its own case. Two sentences in the record are wrong and are corrected here rather
than amended: `0289` and `0290` say UNGATED because that was true when they were cut, and `0290`
describes a language limit as a test gap. `0297`'s new check is sound in the way that matters most
(it compares two independent sources), and it is narrower than its own message claims in one respect.

## 1. Is each patch's stated rule the rule the code implements?

Checked against `compiler/src/lower.rs`, which the chain does not touch, so these readings hold for
any tree on the chain.

| patch | rule as stated | whose rule it is | evidence |
| --- | --- | --- | --- |
| 0284 | a name an `if` carries is declared before the else arm | the reference's | `lower.rs:987-990`: carried names are restored, then the else arm opens |
| 0286 | no join block when neither arm reaches it | the reference's | `lower.rs:1011`: `if incoming.is_empty() { return Ok(()); }` before the else block opens |
| 0287 (2) | a name the arms assign is carried only if bound where the `if` is | the reference's | `lower.rs:945`: `assigned.retain(|name| self.lookup(name).is_some())` |
| 0287 (3) | `!` is an instruction | the reference's | `lower.rs:2146-2152`: `UnOp::Not` to `Inst::Not` |
| 0287 (1) | the else arm is the one at `(depth + 1) * 2` | **the walk's navigation, stated in the reference's voice** | no such expression exists in `lower.rs`; the reference reserves `else_block` at 954 and opens it at 990 |
| 0289 | the free block number leaving a short-circuit is the higher of the join and what the right side left | the second half is the reference's, the first is the walk's bookkeeping | `lower_short_circuit` at `lower.rs:1036`: `right_from = self.blocks[self.current].id`, phi `[(from, decided), (right_from, right)]`. The reference keeps one counter and returns nothing, so a returned number is the walk's own state; the message does not claim otherwise |
| 0292 | module statements are walked in source order | the reference's | `lower.rs:132`: `for item in &program.items`; the reference walks the program as parsed, the tree groups by kind |
| 0294 | a release and a bare `return` carry the range of the last thing lowered, not the call's | the reference's | `lower_expression_inner` sets `self.span = expression.span()` (`lower.rs:2047`); `emit` stamps `self.span` (742-754); the `print` arm restores the call's span explicitly at 2386-2389 with a comment saying why, and the `open`/`read_text` arms do no such restore |
| 0297 | the measured table is held to the emitter in both directions | the check's own | `yma.rs:240-309` |

The recurring shape: one patch in three states the walk's own tree arithmetic as though it were the
reference's. The behaviour has been right each time; the sentence has not. `0287`(1) is being amended
with the reverse check as its own patch.

## 2. Does any patch change behaviour its message does not name?

Nothing found. Three things a reader of the landed history needs, none of them a defect:

- **`0289` and `0290` say UNGATED in their own messages** ("the suite has not run on this commit and
  this message makes no claim that it has"). The suite was run later on the chain tip and was green.
  The messages were not amended. A reader should know which commits were ungated: these two, and
  `0289` is the short-circuit counter, the change with the widest blast radius in the chain.
- **`0290` describes a language limit as a test gap**: "A right side that is a `match`, a `while` or
  an `if` expression is not covered by it". `0291` has the correct sentence ("cannot be written as a
  source at this commit", with the parser's `YEV2004`). Use `0291`'s; `0290`'s reads as an unwritten
  test and there is nothing to write.
- **`0297` compares two independent sources, not a set with itself.** `seen` is built from the
  emitted bytes of each case (`std::fs::read` of the compiled output), `measured_rows` from the
  committed `compiler/tests/yma-lengths.txt`. The failure mode a both-directions check invites is
  absent. What it does not cover: both directions are presence-only. A line the emitter writes with
  the wrong length is in `known` and in `seen`, and passes both halves.

On the stale line itself: on this chain there is none. `bash tools/yma-lengths.sh` on `9b3f5fa`
regenerates `compiler/tests/yma-lengths.txt` to itself (2079 lines, no diff, exit 0, tree still
`dbb1438f`). The new check therefore held on a chain that was already clean, which is what a guard
should do, and it named the line on the tree where the line existed.

## 3. Are the guards real guards?

Reverted by hand at the fix site in `bootstrap/lower/lower.yev` and restored from a backup;
`git revert` does not apply (later commits touch the same code). After each restore: `git status`
clean and `git write-tree` back to the tree above.

| reverted | how | result |
| --- | --- | --- |
| 0289 | `free` back to `join + 1`, and the phi's second incoming back to `right_block` | both `a_short_circuits_right_side_does_not_renumber_the_next_construct` and `a_short_circuit_or_with_a_nested_right_side_numbers_like_the_reference` failed |
| 0294 | both arms return `start, end` instead of the argument's range | `a_release_carries_the_range_of_the_path_it_opened` failed |
| 0286 | `no_join` forced to `false` | `a_join_no_arm_reaches_is_not_written_and_the_else_search_stays_inside_its_if` failed |

Each revert reddened its own case and no other. The control I did not run is `0284`; the three
reverts above stand in for it, since each one moved exactly the case written for it.

## 4. Does the chain leave the tree green, and does CI agree?

- `9b3f5fa` (tree `dbb1438f`): `cargo build --offline --tests` clean; `yma` 13 passed, 0 failed,
  1 ignored; `selfhost_gate` 11 passed, 0 failed, 12.53 s.
- `ff552d8` (tree `3cd9a0c9`): the whole suite, `cargo test --offline --no-fail-fast`, **68 targets,
  843 passed, 0 failed**, exit 0, 105 s. The only change between that tree and the tip is `0297`
  (`compiler/tests/yma.rs`) and `0298` (the write-up), so the 843 carries to the tip with the two
  binaries above re-run there.
- The stage's central number, on `ff552d8`: `YEV=./target/debug/yev bash tools/selfhost/gate.sh
  bootstrap/lower/lower.yev bootstrap/lower/lower.yev /tmp/gate1` printed `declared 61, lowered 62,
  window 0..61, arena 1610612736`, ran in 9 s, and reported **62 of 62, total diff lines 0**. The
  builder's 62 of 62 reproduces on the branch.
- The arena is load-bearing and the tree says so: `tools/selfhost/gate.sh:53` defaults
  `arena=1610612736` and line 97 passes `--arena-bytes "$arena"`. At the default 8 MB arena my own
  walk of the same file stops with `error[YEV5029]`. The number is the gate's, at the gate's arena.

## 5. What is still not covered?

The short-circuit right-side question is answered and it is neither a language gap nor a test gap:
`Match`, `While`, `Loop` and `If` are `Stmt` variants (`compiler/src/ast.rs:441-510`), there is no
`Expr::Match` or `Expr::While`, and a short-circuit's right operand is an `Expr`. A fixture cannot
cover what the grammar cannot express.

## What I could not verify

- **CI.** Run 52745861109 was queued on `ff552d8` and I never saw its conclusion; the branch has
  moved twice since. Nothing in this review rests on it.
- **`0284` as a control.** Not reverted. The three reverts above are the evidence that the harness
  sees this class.
- **The 843-test suite on `9b3f5fa` itself.** Measured on `ff552d8`, with the two affected binaries
  re-run on the tip.
