# Stage 16, item 6: the checkpoint

**The stage is not closed, and this document does not close it.** Item 7 - the rewrite to more than
one file, the catalogue walked, the components delivered with their costs - is still open, and the
stage closes when its number is on main, not when this document exists. A document that reads as the
end of something that is not ended is the defect this phase spent a night correcting, so the census
below is a work list, not a verdict.

**What tree this measures.** `3f83531`, tree `2cc1061f` - the print patch as it landed on main. Every
number below was taken on that tree, with a binary built from it and the 551 conformance cases run one
at a time. No number is carried over from an earlier tree, and the ones that were re-taken on an
earlier tree first were re-taken again here rather than assumed to carry: the tree that measures is
the tree that ships.

**What this is.** The record item 6 owes: the census that says what the remaining work is, the three
decisions this stage made under it, the four defects the work found (two in my own patches), and the
one gap this stage names and does not fix. It is a report, not a claim of work: nothing here is
proposed as done that is not in the tree at `2cc1061f`.

## 1. The census: 149 of 551

The conformance corpus holds 551 cases on this tree: 550 `.yev` programs and one
`source_not_utf8.notutf8`, which is a case because a file that is not UTF-8 is one of the reader's
answers. The census counts all 551, and the earlier 550 was the `.yev` files alone. Run one at a
time:

| What the case does | Cases |
| --- | --- |
| `yev check` refuses it | 260 |
| `yev check` accepts it, `yev build` builds it, the binary runs | 142 |
| `yev check` accepts it and `yev build` refuses it | **149** |

The 149 are the disagreement: a program the front end accepts and the back end cannot emit. One is
`YEV5028` (`a_loop_that_never_ends_is_stopped`: the interpreter stops a run at a ceiling and the back
end does not count statements). The other 148 are `YEV5016`, "not lowered to YIR yet", and they fall
into eighteen families. The family is the construct the message names, cut before the sentence that
lists what the lowering does reach; each count is that many of the 148.

| Family | Cases |
| --- | --- |
| concurrency: a `spawn` the back end does not reach | 28 |
| concurrency: a binding of type `Channel<T>` | 20 |
| handles: a name the block did not lower (`handle`, `handle_b`, `other_task`, ...) | 19 |
| generics: a generic function | 13 |
| numeric: a width other than 64 (`Int8`, `Int16`, `Int32`, `UInt8`, `Float16`, `Float32`) | 11 |
| numeric: an integer literal | 9 |
| concurrency: `group`, `sleep`, `cancel`, `await`, `Shared` | 6 |
| declarations: `extension` | 6 |
| optionals: `Option`, `Result`, `??` | 6 |
| declarations: `macro` | 6 |
| declarations: `trait` | 6 |
| calls: a named argument | 6 |
| contracts: `requires` and `ensures` | 3 |
| collections: `Array`, `Vector` | 3 |
| concurrency: `async fn` | 2 |
| operators: `==` and `!=` on a type the lowering does not know | 2 |
| loops: `for` over a value the lowering does not read | 1 |
| builtins: an arity the source and the back end disagree on (`area`) | 1 |
| **total** | **148** |

Two readings of that table, both of which matter before a vocabulary freeze:

- **Concurrency is 56 of the 148** (`spawn` 28, `Channel` 20, the extras 6, `async` 2): a third of the
  remaining work is one area, and it is the area the language's own part 13 describes most fully.
  Read forward, that makes the next stage's largest single block a part of the language the source
  accepts in full and the back end does not emit at all - not a scatter of small gaps but one
  subject, which is either one item with a plan or the first thing a freeze has to leave open.
- **Declarations the source accepts and the back end does not emit are 18** (`trait` 6, `macro` 6,
  `extension` 6). A vocabulary freeze that kept those words would freeze words the back end cannot
  compile, which is an argument for either emitting them or not freezing them - and it is a decision
  someone has to make before stage 20, not during it. The census cannot make it: it says what the
  back end refuses, and nothing about which words the language should keep.

The census counts programs, not rules: a family of 1 is one program, and a rule pinned by no program
does not appear at all. That limit is the reason the table is a work list and not a coverage claim.

## 2. The three classes of false green, named together

Every number in this document was re-taken because of these three, and each one has an instance from
this phase:

1. **Truncated output.** A suite claim read from the top of a stream is a false green: the line that
   says a target failed scrolls past and the exit code of a pipeline is the exit code of its last
   command. The rule that came out of it: count `test result` lines from a full log file, and sum the
   passed counts from that file. Every gate in this phase has been counted that way since.
2. **A one-directional set.** A guard that checks one direction of a relation and is read as if it
   checked the relation. Three instances: the catalogue guard that ran library-to-file and not
   file-to-library; the conformance `.err` being the only thing holding a diagnostic's words while
   `docs/diagnostics.md`'s message column is held by nothing; and 0326's directory walk, which made
   every file in a directory a module of every program in it - the conformance corpus found that one
   by turning a case's own refusal into a parse error in a file it never names.
3. **An eliminated callee.** A program that builds and exits 0 proves nothing about the function it
   was meant to test if the back end eliminated the call. The struct-return probe printed the right
   answer with the function gone; the way it was established is in §5.

## 3. The print decision, and the three guards that made it true

**The decision.** A list prints in the form the interpreter already writes it: `[1, 2, 3]`, `[]` when
empty, the form the language writes a list literal in (part 16 §16.5) - the same rule `int_text` and
`float_text` follow for their scalars. Deliberately not `render_text`'s form: that renders a tree of
tags where the parentheses group a node's children, and a list of numbers has no tags. Two ideas, two
forms. `List<Int64>` only; a nested list and a list of texts are refused by name, and the sentence
that refuses them says the element type.

**Why it is one patch.** The rule alone would have turned `check` green while `build` still refused
with `YEV5016`, adding one more program to the 149 above. The rule and the back end land together or
the rule does not land.

**The six files.** `YEV3023`'s message said "a program prints a number, a `Bool` or a `String`", which
stops being true when a list prints. The sentence changed in the code, in `docs/diagnostics.md`, and
in the four conformance `.err` files that quote it, in one patch. The `.err` files are the guard: a
message edited in five places out of six is worse than one that has not moved, because the sixth says
the old thing with the authority of a test.

**The three guards, by name,** each of which caught something no test would have:

- **the YIR verifier** refused the first attempt with `YEV5004`: `Inst::Print` admitted only `I64`,
  `F64`, `Bool` and `String`, so the instruction's operand rule was narrower than the checker rule I
  had widened. The verifier caught the emitter before any test did.
- **`yema`'s encoder** refused 155 lines the emitter writes: I had written `incq -24(%rbp)`, which is
  not an instruction YEV's own assembler has. The position is incremented through a register now.
  `slots`, `round_trip`, `yma` and the lib's emission-coverage case all failed on it.
- **the measured-lengths table** refused the patch until the six new lines were measured with
  `tools/yma-lengths.sh` and committed with the change. A line the emitter writes cannot take an
  unmeasured number of bytes.

**The bracket.** With `--count-pushes`, printing a list of three leaves all five counters at zero:
the routine writes straight to the descriptor and builds no text. That is the number that separates
this design from "render to a `String` and print the `String`". **No byte total is claimed**: the tree
has no surface that reports how many arena bytes a run used, and a number nothing measures is not a
number. §7 sizes that surface as the next item.

**The case shape.** The one-element and two-element cases catch what a three-element case cannot: a
separator written after the last element, or missing between the first two, still prints the right
bytes for `[1, 2, 3]`. Watched: the separator changed to `"; "` fails 4 of the 8 cases; the closing
bracket changed to `)` fails 5. A case that passes is worth the shape it exercises, and a shape that
hides a mistake is worse than no case because it looks like cover.

## 4. The `diagnostics_doc` gap, sized

**What it is.** `compiler/tests/diagnostics_doc.rs` checks that every code the compiler raises has a
row in `docs/diagnostics.md`, that the row's anchor exists, that a row names no code the compiler does
not raise, and that one condition keeps one code. It does **not** compare the table's message column
against the code. Breaking that row alone leaves all 13 cases green; that was watched, not assumed.

**What a fix takes.** A case that reads the table's message column and the compiler's format strings
and compares them per code:

- `flatten_placeholders` already exists (`diagnostics_doc.rs:337`) and is the shape the comparison
  needs: the table writes `<type>` where the code writes `{}`.
- A code may legitimately have more than one message - `one_message_gets_one_code_except_the_listed_groups`
  is the case that says so - so the comparison is per code a set of messages, not one string.
- The table's message column also carries prose the code does not ("a program prints a number, a
  `Bool`..."), so the comparison is containment of the flattened code message in the row, not
  equality of the row.

**What it would catch.** A table that has drifted from the code in wording: exactly the defect this
phase hit twice, once in `YEV3125`'s message and once in `YEV3023`'s. **What it would not catch.** A
`.err` that has drifted: that is the corpus's job and it does it.

**Why it is not in this stage.** It needs its own red run and its own care about placeholders; it is
not a line in another patch. Sized: one test case in `diagnostics_doc.rs`, no compiler change, and a
first run that names every row already drifted.

## 5. The struct-return correction, and how it was established

The claim was: "the function was eliminated and its body built at the call site", offered as evidence
that a struct return worked. It was wrong, and it was retracted. What established the retraction:
the emitted assembly was read for the function's symbol, and the symbol was not there - the program
built and exited 0 because the call had been eliminated, so the exit code was evidence of nothing.

The rule that came out of it, now applied to every build that is offered as evidence: **if the thing
being tested could have been eliminated, prove it was emitted before believing the exit code.** The
print patch is the first to be held to it from the start: `nm` on the binary shows `T yev_lib__twice`
for the sibling-import case, and the list-print case greps the emitted text for
`call yev_print_i64_list`.

## 6. The 0326 lesson, stated plainly

0326 (the sibling-import loader, the first half of item 6) passed every gate it was given and was
still wrong about what it was testing, in two ways at once:

- its case `a_file_importing_a_sibling_compiles` was green over a program the project path refuses
  with `YEV3009`, because the loader merged the modules before the rewrite - a flat program in which
  every name is unqualified, which no project produces;
- its directory walk made every `.yev` file in a directory a module of the program, so
  `tests/conformance/cases/` - 550 one-file programs - became one program, and a case's own refusal
  became a parse error in a file it never names. `bootstrap_check` went 2 red on it.

Both were found by gates, not by reading, and both were in a patch that had already passed a full
suite. A green is worth what the case actually exercises, and a suite that has never seen the shape
a change produces cannot say anything about it. That is the struct-return lesson in a different
costume: the exit code was real, and the thing it was taken as evidence for was not.

## 7. Queued, sized, not started

**`--arena-used`: the bytes a run actually used.** Every bracket in this phase was found by trying
sizes until one failed; the reviewer bisected two of them by hand (882 and 1078). A knob of the shape
`--count-pushes` already has - a `.data` counter incremented by the bump allocator's own advance,
printed at exit beside the five - turns every future bracket from a bisection into a number. Size: one
counter, one line in the allocator, one line in the exit report, one test that a program that
allocates n bytes reports n. It lands after this checkpoint, as its own patch.

**Method-call lowering.** Refused by the **checker**, not the lowering: `xs.len()` answers `YEV3064`
"`List<Int64>` has no method `len`: write `len(x)` - a method call is not lowered to machine code
yet" (`checker.rs:3174`). The checker has no method resolution at all, and `link.rs` deliberately does
nothing with `Item::Extension` ("the methods are functions named after the type... which the rewrite
does with the environment"). So the item is three things: resolution in the checker (a method name to
an extension method, by the receiver's type), the call convention in the lowering (the receiver is the
first argument), and the rewrite's naming for extension methods. It is **not** in the census: the
corpus's method-call cases are negative cases pinning `YEV3064`, so they count as refusals by check
and never reach the build. It needs its own probe count before it is sized as work, and that is the
first thing to do when it starts.

**The manifest's entry is a path.** `entry = "src/main.yev"`, a path from the project root, not a
module name: `src.main` and `main` are both refused with `YEV2031`, and `compiler/tests/cli.rs`'s
project build test already writes the path form. This is a doc item, not a defect: the sentence
belongs in the spec beside the project path's description.

## 8. The false-sentence catch

One instance tonight where the wrong thing was a sentence about a test rather than a number in one: a
commit message said "Watched: with the table left at the old wording, `diagnostics_doc` fails". The
red run that was meant to earn that sentence passed, which is what said the sentence was false - the
guard was not where I had assumed it was. The message was corrected before the patch was sent, and
the correction is the one in §4.

The general form: a sentence about a guard is a claim like any other, and the only thing that makes it
true is running the guard and watching it fail. Writing the sentence first and running the check
second is how a false green gets into a record that no test reads.

## 9. What this stage owes next

1. Item 7: the rewrite and the catalogue walk, adding only - the flat form, the single file and every
   existing test stay working.
2. The two back-end holes, in their own stage before stage 20 freezes the vocabulary: the struct
   return, and method-call lowering (§7).
3. `--arena-used`, then the brackets re-taken with it.
4. The `diagnostics_doc` message-column test (§4), and the manifest entry sentence (§7), as their own
   small patches.
