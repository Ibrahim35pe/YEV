# Stage 16, final review: the interface framework at `0cc2fc3`

Reviewer: the review agent. Tree reviewed: `0cc2fc3`, tree
`89e0c207aaea71f92cc69b25f0c90fd445777261`, with a compiler built from it. This is the close of
stage 16: it covers the checkpoint, the catalogue decision, the natural shape, the multi-slot return
convention, the 31 deliveries and the guard that ties a delivered row to the node it builds. The
second review (`docs/reviews/phase-16-2.md`) covered items 0 to 5 at `80fdd39`; this one does not
repeat it except where a number moved.

## Verdict

The stage holds. Every claim it makes about itself was checked against the tree and, where the claim
was a guard, by breaking the thing the guard protects and watching it go red. The census reproduces
to the case, the catalogue is a correspondence rather than a count, the delivered rows are the nodes
the render names in the catalogue's order, the natural shape builds and runs, the multi-slot return
has a test that fails when the call it needs is removed, and the suite is green at the tip: 901
passed over 76 result lines, 0 failed, 4 ignored.

One claim is not held by anything that would fail if it were wrong, and it is the stage's headline:
**the census**. The corpus survey test asserts only that the four outcomes sum to the corpus, not
what each one is, so five cases moving from "builds" to "refused by the build" leaves the suite green
and the table in `docs/bootstrap/stage-16-checkpoint.md` stale. The numbers in this review are my own
run, not a pinned value.

## 1. The census, re-run at the tip

`1aec85b` was the tree the checkpoint measured; two code commits have landed since. Re-run at
`0cc2fc3`, all 551 cases one at a time through `yev check` and `yev build`. The corpus is 551 because
`cases()` in `compiler/tests/native.rs` takes `.yev` and `.notutf8`, and
`source_not_utf8.notutf8` is the 551st: a file that is not UTF-8 is one of the reader's answers. The
earlier 550 counted the `.yev` files alone, and this review counted them the same way before the
disagreement was found:

| outcome | cases |
| --- | --- |
| `yev check` refuses it | 260 |
| `yev check` accepts, `yev build` builds, the binary runs | 142 |
| `yev check` accepts, `yev build` refuses | 149 |
| of those: `YEV5016` | 148 |
| of those: `YEV5028` | 1 |

The eighteen families reproduce exactly, classified from the construct each diagnostic names: spawn
28, `Channel` 20, handles 19, generics 13, numeric widths 11, integer literals 9,
`group`/`sleep`/`cancel`/`await`/`Shared` 6, `extension` 6, optionals 6, `macro` 6, `trait` 6, named
argument 6, contracts 3, collections 3, `async` 2, operators 2, `for` 1, `area` 1. Concurrency is 56,
declarations 18. Two code commits - a calling convention and 31 constructors - moved none of it,
which is what the checkpoint would predict and is worth having checked rather than assumed.

## 2. The catalogue: a correspondence, and the swap run by hand

- The document has 79 rows, 79 distinct names, once each: 5 delivered, 31 expressible, and 43 across
  seven reasons (`needs-an-input` 14, `needs-an-event` 12, `needs-a-theme` 6, `needs-a-host` 5,
  `needs-an-engine` 3, `needs-a-drawing` 2, `needs-a-router` 1). 5 + 31 + 43 = 79 and the reasons sum
  to 43.
- `docs/bootstrap/ui-catalog.txt` has the same 79 components with 36 delivered and 43 not, plus six
  `helper` rows. The document's delivered five are the five the file marked delivered when it was
  written; the file now carries the 36 the library builds.
- The library program builds and runs: `yev build bootstrap/ui/element.yev` succeeds, the binary
  prints 39 lines, the first three are the sample tree's, and the remaining 36 are one line per
  delivered component, each rendering as its own name or `Name(...)`.
- **The guard is a correspondence, and I ran the swap the route could not.** `every_delivered_component_is_the_node_the_render_names_at_its_own_position`
  takes its names and its functions from `docs/bootstrap/ui-catalog.txt` (`delivered_in_order` parses
  the file; there is no constant beside the test), compares the k-th rendered line to the k-th name,
  and then reads the library's `let delivered: List<Element> = [...]` as source and requires entry k
  to call the function the catalogue names for component k, or that function's own helper. Swapping
  `Icon`'s and `Badge`'s functions in the catalogue file fails it at `ui_catalog.rs:319`; restored,
  all four `ui_catalog` tests pass. The route reasoned about this red and did not run it; it is run.
- The borderline is named. The rule's two sentences - a component shows either a value the reader
  sets through a control, or children the tree holds - are applied to the rows that need it, with
  `Toggle`, `TextField`, `Slider` and `Picker` named as the first kind and `ScrollView`, `TabView`
  and `TabBar` as the second, and the row for each saying which it is. That is the edge named rather
  than a rule pretending to have none, and it is the standard this document was asked to meet.

## 3. The natural shape

`the_natural_shape_renders_what_the_flat_form_renders` builds a program that writes the tree with a
recursive struct (`Element` holding `List<Element>`), renders it with a recursive function, and
asserts the exact line `Column(Text,Row(Button,Label),Text)`. It builds, runs and matches. The claim
it supports is that the library's shape is expressible in the language as written, not that the two
paths print the same 39 lines - that comparison is the catalogue guard's job, above.

## 4. The multi-slot return

`a_result_wider_than_a_slot_returns_through_the_pointer_the_caller_passes` holds seven shapes at six
fields: a call's result returned from a function, two calls deep, from a match arm, discarded, with a
list field, from a parameter, and from a field. Three things make it fail if it stops testing the
convention:

- six of the seven name the instruction they must keep (`call yev_make`, `call yev_wrap`,
  `call yev_inner`, `call yev_outer`, `call yev_pick`, `call yev_drop_it`) and assert it is in the
  emitted assembly, so a case whose call the inliner removed fails rather than passes;
- every case compares the native run's status, output and stopped text against the interpreter's for
  the same source, so a build that agreed with its own pinned answer but not with the interpreter
  would fail;
- every case also pins the answer as a literal in the test, so the interpreter is held to a third
  value rather than supplying the expected one.

I read the test and ran it; it passes at this tree. The two cases that name no instruction
(`from_a_parameter`, `from_a_field`) are the ones where the inliner does remove the call, and the
test says so in its comment rather than leaving it to be discovered.

## 5. The two questions the stage names and does not settle

**Whether an interaction model should exist.** 26 of the 43 not-delivered components wait on it (12
`needs-an-event` and 14 `needs-an-input`), which makes it the largest single item in the catalogue.
My recommendation is not to build it in stage 16 and not before the vocabulary freeze, and to build
it as a language feature afterwards rather than as a UI one. The smallest form that would move the 12
is a handler value carried by a node - a function value of the state it writes - with one dispatch
point where the run loop reads it; the render stays pure, and the checker gains one rule about the
handler's type. The 14 need the value channel as well, and the state engine already has cells and
re-runs, so the input path is a handler that writes a cell and a render that reads it back. What it
costs to wait is a library that renders static trees, which the catalogue states row by row, and that
is a stronger claim than 79 tags and 43 "not yet". What it costs to build early is a language feature
settled in the wrong stage: events change the type system's surface (a function value that closes
over state), and the freeze is where that belongs.

**What the freeze should do about the 18 declaration cases.** They are not one item but two. By case
name, all six `trait` cases and all six `extension` cases are method dispatch - `trait_method_call`,
`inherent_method_wins_over_a_trait_method`, `field_wins_over_a_method_of_the_same_name`,
`method_call`, and four `@derive(Eq)` outputs that generate an extension method - and all six `macro`
cases are expansion (`a_macro_is_replaced_by_its_template`, three forwarding templates, a mutual pair,
and one about names around an argument). Dispatch is one back-end item with one cost: a resolution
rule and a call convention. Expansion is a front-end item: the checker already expands, and the
lowering sees the unexpanded form on this path, which is a defect in the lowering's input rather than
a missing back-end feature.

My recommendation is to keep all three words in the frozen vocabulary and to schedule dispatch before
the freeze, with the 12 cases as its acceptance. Removing `trait` and `extension` from the vocabulary
to avoid one back-end item would remove the type system's shape from a language that already types
both, and a freeze that keeps the words while the back end refuses them is only honest if the refusal
table (which exists, `YEV5016` by construct) is the place a reader is sent. `macro` is the cheapest of
the three and should be fixed before the freeze rather than frozen around.

## 6. What is claimed and not held

- **The census.** `every_case_the_corpus_holds_is_accounted_for` counts the four outcomes and asserts
  their sum equals the corpus. It did not pin 260, 142, 149 or 148, so the table the stage's plan
  rested on could drift with the suite green. Fixed in the patch that follows this review: the five
  numbers are `assert_eq!`s in that test, with the checkpoint's table as their source, and writing
  them down is what found that the table itself said 550 and 259 where the tree answers 551 and 260 -
  the `.notutf8` case, counted by the test and missed by both the checkpoint and this review.
- **The reasons.** The catalogue file carries a status and a function per component, not a reason, so
  nothing fails if a reason in the document stops being true. The document's own standard - a row
  with no reason is a component nobody has thought about - is held by the document, not by the tree.
- **The prose.** §19.7 and §18.3 now say what the tree does, but no test reads a spec sentence; that is
  the state of every part and not a stage-16 defect, and it is recorded here so the next reader knows
  which claims are guarded and which are reviewed.

Everything else in this stage is held by something that fails when it is wrong: the catalogue by the
guard and its swap, the deliveries by the render and the count, the struct return by seven cases with
instruction assertions, the mask walk by 1488 pairs and a wrong-predicate run, the brackets by
bisection and their constants, and the self-hosting walk by the gate.

## What I could not verify

- **CI on this tip.** Run 52870347443 was queued on `0cc2fc3` and I did not see its conclusion. CI was
  green on `df931e1`.
- **The reason column's content**, for the reason above: nothing can check a reason, so my read of the
  borderline paragraph is a read, not a measurement.
- **The 31 constructors' behaviour beyond building and rendering.** They build, they run, they print
  their names in order; whether each node would do what its component is for is the interaction model
  the catalogue says is not there.

## Measured, and on what

`0cc2fc3` (tree `89e0c20`), a compiler built from it: the corpus census over all 551 cases (two
commands each), the eighteen families classified from the diagnostics, the catalogue parsed by my own
script, `bootstrap/ui/element.yev` built and run (39 lines), the 36 rendered lines matched to the 36
delivered rows in order, one swap of two functions in the catalogue file watched red and restored,
the four UI test binaries (18 passed) and the struct-return case, and the suite in two runs over 76
result lines: 901 passed, 0 failed, 4 ignored.
