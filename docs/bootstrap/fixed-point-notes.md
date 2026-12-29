# YEV phase 13 - the lowering in YEV, session record

Rewritten after a box restart lost the previous copy at 22:04. Older detail lives in the transcript
(observation DB, chat_events for this agent) and in the patches under /workspace/.

## Where the work stands

- Working clone: `/tmp/fresh96` (workspace box). Local `main` tip `b041583`, tree `aebbd427` = 0231.
- 0231 `b041583` "lower: carry a name an `if` assigns", base `6d5d2a0`/`e491e909`. Patch:
  `/workspace/0231-ifcarry.patch` (also `/workspace/0001-lower-carry-a-name-an-if-assigns.patch`).
  Gates on that tree: fmt exit 0; clippy exit 0; `cargo test --tests -- --test-threads=2` exit 0,
  62 targets, 802 passed, 0 failed; `cargo test --doc` exit 0, 1 passed; `bootstrap_lower` 18 passed
  (CASES 548, LOWERING 141, CLAIMED 81); `format.rs` COMMENTS 2552.
- 0231 added: the walk state carries `free` (next block id it may open) and `block` (the block it
  writes into), so no allocator reads a block number back from `insts`; the `if` carries the names
  its arms assign, bounded by the `Then`/`Else` spans; the else arm starts from the names as they
  were before the `if`; the join's phis are values; a loop's back edge leaves from the block the
  body ended in. CLAIMED 78 -> 81; LOWERING stays 141.
- Uncommitted on top (0232 so far): `walk_while` bounds its carried scan by
  `body_end(lines, body_at, depth)` - the same bound `walk_for` had. That was the whole `split_lines`
  refusal in the fixed-point run (the loop's carried set was every name assigned below it in the
  file). Fast loop after the fix: `lp1` (name in loop, another after it) SAME; `lp3` (`if` in a
  loop, name after it) SAME; `sl1`, `sl2`, `ic`, `ic2`, `sl` SAME; `lp2` (loop inside an `if`, name
  in the arm after the loop) DIFF on declaration order only.

## 0232 still needs

1. The declaration-order fix (see the correction below), the rule in `docs/bootstrap/lower.md` with
   `lp2` as its case, and `lp1`/`lp2`/`lp3` as `a_loop_carry_is_written`.
2. fmt, clippy, the full suite at `--test-threads=2` + `--doc`, commit, `git format-patch`, report
   with gates, base `b041583`/`aebbd427`.

## The order correction (do not write the rule until this is settled)

Rule as I first reported it - "handed, then opened, then joins, then exits" - does not match the two
blocks measured for `lp2`:

MINE:   c v0 | x v1, y v2, i v3 | x v1, i v3, y v2 | x v9, i v10 | x v21, i v22 | x v28, i v29, y v30
THEIRS: c v0 | x v1, y v2, i v3 | x v9, i v10 | x v21, i v22 | x v1, i v3, y v2 | x v28, i v29, y v30

SETTLED from the instruction stream: `v9`/`v10` are the LOOP's header phis
(`v9 phi Int64 (b1:v7,b4:v19)`, `v10 phi Int64 (b1:v8,b4:v20)`), and `v21`/`v22` are the `if`'s join
phis. So the compiler's order is: entry locals; the loop's header declarations; the `if`'s join
phis; the `if`'s carried declarations (at the values they held on the way in); the loop's exit phis.
That is not nesting order and the "handed before opened" sentence is wrong - it is thrown away, not
amended. What the compiler is doing is consistent with the parent's hypothesis: value numbers are
assigned when a construct is walked, but declaration lines are emitted with the block they belong to,
in block order (the `if`'s incoming declarations land with a late block, after its join). The order
fix follows from that: emit each declaration with the block it belongs to rather than at walk time.

## The two walls, measured

- `span_text` stop (the next construct after the loop fix): its body is text concatenation -
  `Binary + (Binary + (Call int_text (Var start)) (Str 2e2e)) (Call int_text (Var end))` - `+` over
  `String`, which the walk does not build. Its own construct; own patch; behind 0232 and the ceilings.
- `YEV4042` at 24 functions: "this program ran 20000000 statements, the most this interpreter runs"
  (exit 1, `i = i + 1`). `compiler/src/interp.rs:54`, `MAX_STEPS: u64 = 20_000_000`.
- `YEV5029` (native, 8 MB arena) at startup on the full tree, 9 ms.
  `compiler/src/native.rs:74`, `ARENA: usize = 8 * 1024 * 1024`, read at `:300`, `:6072`, held by the
  test at `:6515`-`:6530` (that test must hold the emitted arena to the size asked for).

## Parent's decision (22:04): both ceilings become parameters

Defaults unchanged (8 MiB, 20 million), threaded from the CLI, read nowhere else; the runaway guard
stays a guard. Two assertions pin the defaults (default arena 8 MiB, default budget 20 million) so a
later change is a visible decision. Doc entry quotes the `MAX_STEPS` comment ("a ceiling on this
interpreter, not a statement about the program") and says why: a language whose compiler cannot
compile itself because of a hard-coded number has a defect in its design, not a program that is too
big. Measurements owed: statements the full 60-function run needs (interpreter's own counter at exit)
against 20,000,000; bytes the full tree needs against 8,388,608. Every report names the limits used.

## Tools that work

- Fast loop: `/tmp/dbg` holds a copy of lower.yev with the three paths at `/tmp/dbg` and a built
  `lower`; per case `yev ast X > tree.txt; cp X source.txt; yev typetable X > types.txt; ./lower`
  and diff against `yev lower X`.
- Prefix harness: `/workspace/yev-wip/prefix-run.py N [timeout]` runs the lowering in YEV over the
  first N functions of lower.yev (needs `/tmp/fp/probe.yev`). ~1 s at N=3, N=8 completes.
- Probe: `/workspace/yev-wip/probe-0232.yev` = lower.yev with paths at /tmp/fp and two prints (the
  function name, and `stop at line` when a body fails).
- Build env: `export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/yev-target CARGO_INCREMENTAL=0`;
  release interpreter `/tmp/yev-target/release/yev` (the debug one is far too slow for runs).
- Detached processes are killed when a bash call returns; a run must fit one call (120 s) or use a
  prefix.
