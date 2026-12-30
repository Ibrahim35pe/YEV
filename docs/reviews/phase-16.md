# Stage 16 review: the interface framework, items 0 to 5

Reviewer: the review agent. Tree reviewed: `e6db786`, tree
`20e6bff7d7622c39526240fa8e483e6439b78a9c`. This is the stage as it stands on main, with items 6 and 7
still being built; `0314`, `0317` and `0318` were landing behind this commit when it was read, so the
tree may have moved. Every number below names this tree.

## Verdict

The numbers hold. Every count the stage reports is the count this tree produces, and I took each one
from the tree rather than from the test's own assertion where there was another way to take it. The
guards are guards on the side that matters most - the catalogue is held to the specification in both
directions and fails when either side moves, the mask walk catches a wrong predicate, and the byte
brackets are tight enough to be real - with one floor: the catalogue's not-delivered side is checked
by nothing, so the library can grow a component and the catalogue will not notice.

What does not hold is the record around it. Three sentences on main contradict the tree they were
written for: a builtin count, the "no state" opening of §19.7, and a pointer to a list that is not
where it says it is. None of them touches a measurement; all of them are the kind of sentence this
project treats as a defect. The layout item is not in this tree, so its two numbers are not in this
verdict.

## 1. The numbers, and how each was taken

All on `e6db786` (tree `20e6bff7`), with a compiler built from that tree and the two programs built
and run directly.

| the stage says | this tree produces | how |
| --- | --- | --- |
| the sample renders `Column(Text,Row(Button,Label),Text)` | yes, and the whole stdout is that line, `records complete`, `24` | built `bootstrap/ui/tree.yev`, ran it |
| the render's counters are `0 0 0 12 0` | yes | built with `--count-pushes`, read the five lines after the three |
| the record is unchanged and the bracket is 1024 runs, 512 stops with `YEV5029` | yes; the true minimum is 882 bytes (881 fails) | bisected `--arena-bytes` to the byte |
| the state engine answers `2 of 5`, `1 of 5`, `0 of 5` | yes, with `refused: 3 is not a field of this screen` and `64 pairs, 0 wrong` | built `bootstrap/ui/state.yev`, ran it |
| the state counters are `0 0 0 26 0` | yes | `--count-pushes`, five lines after the five |
| its bracket is 1024 runs, 512 stops | yes; the true minimum is 917 bytes (916 fails) | bisected |
| the catalogue is 80 entries, 79 names, 5 delivered | yes: §19.2 has 80 entries and 79 distinct names, the catalogue file has 79 lines, 5 delivered and 74 not, and the two name sets are equal in both directions | parsed §19.2 and the catalogue file with my own script, not the test's |
| the layout is `30: 2 4 7 total 12`, `60: 4 7 11 total 18`, counters `7 0 0 26 0`, bracket 2048 / 1024 | **not in this tree**: no layout program, no such string, and no test names it | searched the whole tree for the numbers |

The two bisections are the numbers behind the brackets, and they matter for §2: the sample needs 882
bytes of 1024, and the state program 917 of 1024. The brackets are not loose.

One number in the tests is not a number in the tree: `compiler/tests/ui_state.rs` names its counter
case `the_updates_copy_twenty_one_times` and asserts 26, which is what the tree answers and what the
case's own comment says. The name is stale by five, and a reader who trusts the name will go looking
for a regression that is not there.

## 2. Guards, or floors

**The catalogue is held to the specification, and it is a real guard.** `catalogue()` reads
`docs/spec/19-user-interface.md`, parses §19.2 between its heading and `YEV-UI-02`, and compares the
names it finds with the catalogue file in both directions. Broken, not read: adding a component to
§19.2 makes `every_component_in_the_catalogue_is_answered` fail, and flipping one delivered entry to
not-delivered makes `a_delivered_component_has_its_function` fail. A component added to §19.2
tomorrow fails twice - once on the pinned 79 and once on the missing name - so the answer to "would
it fail tomorrow" is yes, twice.

**The not-delivered side is a floor.** For an entry marked not-delivered the function column is `-`,
and the test asserts that `fn -(` is not in the library, which is true by construction. Broken, not
read: I added a real `fn stack_tag(` to `bootstrap/ui/tree.yev` while `Stack` stayed
`not-delivered -`, and the catalogue test still passed, 2 of 2. Nothing links the library's function
names to the catalogue, so the library can grow a component the catalogue says it does not have.

**The mask walk is a real guard and its domain is a choice, not a limit.** The walk compares
`reads(mask, field)` with a shift-and-test reference over fields 1, 2, 4, 8 and masks 0 to 15, which
is the complete domain of a four-field screen. Broken, not read: changing `reads` from `>= field` to
`> field` answers `64 pairs, 15 wrong` and the test fails. On a wider screen: I widened the same loop
to eight fields and 256 masks and the same comparison answers `2048 pairs, 0 wrong`, so the property
holds past the tested bound; the walk simply does not cover it. A screen with more than four fields
is untested, not broken.

**The byte brackets bound something, and tightly.** A program that allocated 16% more than the
sample would fail at 1024. The brackets are two fixed points, not a measurement of the cost, so they
are a brittle guard: any change that adds 143 bytes to the sample turns the test red without anything
being wrong. That is the cost of a guard that is this tight, and it is worth paying once and
watching.

## 3. What the stage claims that the tree does not support

- **`docs/spec/18-engines.md` §18.3 says "its only builtin is `print`".** The tree names 42:
  `compiler/src/checker.rs` `builtin_function_names()` lists `print`, `some`, `ok`, `err`, `range`,
  `len`, `get`, `has`, `keys`, `values`, `subsequence`, `panic`, `assert`, `open`, `create`,
  `read_text`, `text_length`, `text_slice`, `text_byte`, `int_text`, `float_text`, `float_parse`,
  `spawn`, `join`, `cancel`, `await`, `sleep`, `channel`, `send`, `receive`, `close`, `stream`,
  `next`, `with_timeout`, `group`, `spawn_in`, `join_group`, `cancel_group`, `group_live`,
  `write_text`, `read_bytes`, `push`. The sentence predates the stage, but the stage rewrote it and
  kept the claim, and a record correction is where a claim like that gets fixed.
- **§19.7 opens "There is no interface framework, no state, no navigation and no rendering".** This
  stage delivers `bootstrap/ui/tree.yev` and `bootstrap/ui/state.yev`, with nine tests over three
  binaries, all green here. Whatever "framework" is meant to exclude, "no state" is now false in the
  same part that describes the state engine two paragraphs later.
- **§19.7 says the delivered list "is stated as a list under YEV-UI-02".** There is no list under
  YEV-UI-02: the requirement's paragraph is four sentences and no table. The list is
  `docs/bootstrap/ui-catalog.txt`, and the part does not name it.
- **`ROADMAP.md` row 16 still says "not started"** at a tree carrying six stage-16 commits. The row
  is the plan's own record of the stage, and it is the first thing a reader of the roadmap sees.

## 4. The headline: five of seventy-nine

Each of the five is real in one sense and thin in another. `Column`, `Row`, `Text`, `Button` and
`Label` are delivered as functions in `bootstrap/ui/tree.yev`, and each one is a name:
`fn column_tag() -> String { return "Column"; }` and its four siblings. What is delivered is the
node's tag, which the render prints and the tree can carry; what is not delivered is anything a
component does - no layout, no styling, no interaction, no measurement. The catalogue's own header
calls the third column "the library function that provides it", which is accurate if a reader takes
`column_tag` for what it is.

So the number is honest as a count of named node kinds and would mislead a reader who takes
"delivered component" for a component with behaviour. One sentence in the catalogue file saying what
delivery means here would close that gap, and it is the cheapest thing in this review to fix.

The 74 are real as not-delivered: the catalogue names each one with `-`, the file and the
specification agree in both directions, and no function for any of them is in the library. That is
true today and, per §2, nothing would tell anyone if it stopped being true.

## 5. What I could not verify

- **The layout item.** No program, string or test in this tree carries `30: 2 4 7 total 12`,
  `60: 4 7 11 total 18`, or the counters `7 0 0 26 0`; the layout bracket at 2048 / 1024 likewise.
  It is not on `e6db786`, so it is not in this verdict, and the second review at the close of the
  stage is where it belongs.
- **The commits landing behind this one.** `0314`, `0317` and `0318` were in flight. If `0318`
  corrects any sentence in §3 above, that correction is not in this reading.

## Measured, and on what

- `e6db786` (tree `20e6bff7`), built with `cargo build --offline`: the two programs' stdout, their
  `--count-pushes` counters, four bisections of `--arena-bytes`, the three UI test binaries
  (`ui_tree` 4, `ui_state` 3, `ui_catalog` 2; 9 passed, 0 failed), and five mutations, each reverted
  with `git status` clean afterwards: a component added to §19.2, a delivered entry flipped, a
  not-delivered component implemented in the library, the mask predicate broken, and the mask walk
  widened to 2048 pairs.
- The counts of §19.2, of the catalogue file and of §18.1's engine rows are my own parse of those
  files, not the tests' answers.
