# Stage 16, second review: items 0 to 5 and the census, with 6 and 7 open

Reviewer: the review agent. Tree reviewed: `80fdd39`, tree
`33ab1ef5e2dc32c6c21a66a0b1277be39895ade5`. Every number below was measured on it with a compiler
built from it. Three patches are in flight and not in this reading - the mask walk widened to 1488
pairs, and the two arena brackets moved into constants - so the state sample here still walks 120
pairs and both brackets are still written into the cases.

**This is not the close of the stage.** Items 6 and 7 are still open, and the stage closes when
item 7's number is on main; a final review follows then. What this one covers is the stage as it
stands at this tree - items 0 to 5, the pattern they kept meeting, and the census of what check
means today.

## Verdict

The stage's numbers hold at the close. The catalogue is 5 of 79 with the file and the specification
agreeing in both directions, the two samples render and copy what they say, the layout prints its
two lines and its counters, and the sixteen UI tests are green. The headline is honest now for a
reason a reader can check: §19.7 says what "delivered" means in this catalogue, and the answer is a
function that answers a component's tag rather than a component that behaves.

Two things do not hold, and both are about the distance between what the tree accepts and what it
builds. **Check does not mean buildable**: 149 of the 550 conformance cases pass `yev check` and are
refused by `yev build`, in about twenty construct families, and every one of those refusals says
"not built yet" rather than "not allowed". And **a build does not mean a construct is supported**:
this back end eliminates functions and folds calls, so a probe can build, run, and answer the right
value with the code it meant to test removed - which is what happened to the first struct-return
probe I ran, and §4 is that story.

## 1. The numbers at the close

| the stage says | this tree produces | how |
| --- | --- | --- |
| the catalogue is 80 entries, 79 names, 5 delivered | yes: §19.2 has 80 entries and 79 distinct names, the file has 79 entries with 5 delivered, and the sets agree both ways | my own parse of both files, not the test's |
| the sample renders `Column(Text,Row(Button,Label),Text)`, `records complete`, `24` | yes | built and ran `bootstrap/ui/tree.yev` |
| the render's counters are `0 0 0 12 0` | yes | `--count-pushes` |
| the state engine answers `2 of 5`, `1 of 5`, `0 of 5` and `120 pairs, 0 wrong` | yes | built and ran `bootstrap/ui/state.yev` |
| the state counters are `0 0 0 28 0` | yes | `--count-pushes` |
| the layout prints `30: 2 4 7 total 12` and `60: 4 7 11 total 18` | yes, with `60: 4 total 9` and `60: total 8` after them | built and ran `bootstrap/ui/layout.yev` |
| the layout counters are `7 0 0 26 0` | yes | `--count-pushes` |
| the tree sample's arena bracket is 1024 runs / 512 stops | yes; the bisected minimum is 882 bytes (881 stops with `YEV5029`) | bisected `--arena-bytes` |
| the state sample's arena bracket is 2048 runs / 1024 stops | yes; the bisected minimum is 1078 bytes (1077 stops) | bisected |
| the UI tests are green | 16 passed over four binaries: `ui_tree` 6, `ui_state` 3, `ui_catalog` 3, `ui_layout` 4 | `cargo test` |

## 2. The pattern: a number that can move lives in one place

Three numbers in this stage were copied into a name or a sentence instead of being referenced from
one place, and all three went stale:

- **The counter case** was named `the_updates_copy_twenty_one_times` and asserted 21, then 26, then
  28, as the sample grew. The name moved on the third change only. It is now
  `the_updates_copy_twenty_eight_times`, and the case carries the sequence so the next person does
  not have to reconstruct it.
- **The arena bracket case** was named `the_updates_fit_a_kilobyte_and_not_five_hundred` and asserted
  2048 and 1024. The bracket moved at 0319 and the name did not. The numbers now live in `RUNS_AT`
  and `STOPS_BELOW`, the case is named for the property, and the same treatment was given to the
  tree sample's bracket with its own re-measurement (882 bytes) and a comment saying why the two
  brackets differ rather than tracking each other.
- **The mask walk's comment** claimed "every valid field from 1 to 2^61" over a walk of five fields.
  The fix makes the claim true rather than smaller: 62 fields against 24 masks, 1488 pairs, and the
  wrong-predicate run answers 23 wrong of 1488 where the five-field walk caught 15 of 120.

The same lesson is already written in the tree one level up: `COMMENTS` in `compiler/tests/format.rs`
is a pin that moves when the comments move, and the patch that widened the mask walk moved it from
2734 to 2736 in the same commit rather than leaving the gate to find it.

## 3. What check means

The corpus census, measured by running both commands over every case in `tests/conformance/cases`:

| outcome | cases |
| --- | --- |
| `yev check` accepts and `yev build` produces a binary | 142 |
| `yev check` accepts and the build stops at the lowering (`YEV5016`) | 148 |
| `yev check` accepts and the back end refuses (`YEV5028`) | 1 |
| the checker itself refuses, with its own code (`YEV1xxx`-`YEV3xxx`) | 259 |

So **149 of 550 programs a reader would call well-formed are not buildable**, and every one of the
149 says "not built yet" in its own words: "is not lowered to YIR yet" or "is not compiled to machine
code yet". None is a "not allowed" refusal. The classes behind the 149, which are the work that has
to close before the vocabulary freeze:

| cases | class |
| --- | --- |
| 32 | a binding of a type the lowering does not carry: `Channel<T>`, `Int8`/`Int16`/`Int32`/`UInt8`, `Float16`/`Float32`, `Option<T>`, `Result<T, E>`, `Array<T>`, `Vector<T>`, `Map<K, V>` |
| 25 | a `spawn` of something other than a function of this module |
| 19 | a name that is not a `let` this block lowered |
| 13 | a generic function |
| 9 | an integer literal, including one outside `Int64` |
| 6 | `trait` |
| 6 | `macro` |
| 6 | `extension` |
| 6 | a named argument |
| 6 | a call the lowering does not reach: `group`, `sleep`, `cancel`, `await` |
| 3 | a `spawn` of a function that returns `Int64` |
| 3 | a conversion to a narrower type |
| 2 | an async function |
| 2 | a parameter of a type the lowering does not carry |
| 2 | `??` on a value whose type the source does not write |
| 2 | `requires` / `ensures` |
| 2 | `==` / `!=` on a type the lowering does not carry |
| 1 | a result of a type the lowering does not carry |
| 1 | `YEV5028`: a loop that cannot leave on its condition |

The "not allowed" refusals are a different thing and are not in that count: they are flags, they
fire on any program the flag applies to, and they have their own codes. `--target
aarch64-unknown-linux-gnu` gives `YEV6027`; `--freestanding` on a program that allocates gives
`YEV6028` naming the function and the line. Neither fires on a plain `yev build`.

The qualifier, and it matters: check is not silent about all of it. A method call is refused by the
**checker** with `YEV3064` - "`String` has no method `len`: write `len(x)` - a method call is not
lowered to machine code" - and reading a tuple by position is refused with `YEV3053`. So check means
"well typed, and here is the one place the machine-code path is named", and it does not mean "the
build will produce a binary".

## 4. A build is not proof: the struct return, and the fourth green that was not one

A function returning a struct is the case the stage's own sizing called out, and the first probe I
ran on it built and answered the right number for the wrong reason.

| program | `yev check` | `yev build` | what the binary holds |
| --- | --- | --- | --- |
| `fn make(n: Int64) -> One`, one field, `n` read from a file, one `return` | 0 | 0 | **no `yev_make` symbol**: the callee was eliminated and its body built at the call site, so there was no call to return from. It prints `5` |
| the same function with an `if` and two `return`s | 0 | 1, `YEV5028`: "a `One` returned from a function is not compiled to machine code yet" | - |
| `fn make(n: Int64) -> Three`, three fields, `n` read from a file | 0 | 1, `YEV5028`, the same sentence with `Three` | - |
| the three-field version with `Three(1, 2, 3)` written inline | 0 | 0 | the call was folded; it prints `1` |

The rule in the tree is `slots_of(result) > 1` at `compiler/src/native.rs:1888`, and it refuses a
call whose result is wider than one slot rather than reading a register that holds only its first
slot. Nothing in this back end carries a struct result: a one-field struct is two slots, its own and
its field's, and the two programs above that built did so because the call the rule is about was no
longer in the module.

So the hole is the builder's, and it is narrower than "a struct return": **a call whose result is
wider than one slot**, which needs a return convention. What is new in this review is the other half
of the same story: **a build is not evidence that a construct is supported**. The only way to know a
probe ran the code it meant to test is to look for the symbol, not the exit code.

That is the fourth green in this stage that was not one - after a suite read truncated at the call
budget, a set check that ran in one direction, and a pin read from a working tree - and it is the
only one of the four that can happen with nobody doing anything wrong: the command succeeded, the
program printed the right answer, and the code under test had been removed before it ran. Every
probe claim in §3 that survives is main-line code whose binary carries `yev_alloc` and
`yev_print_i64` and whose output is in hand.

## 5. What I could not verify

- **The three patches in flight.** The mask walk at 1488 pairs, and the two bracket-constant patches,
  are not in this tree. The state sample here is the 120-pair walk and both brackets are still in
  their cases' names and literals.
- **The layout's arena bracket** at 2048 / 1024. I took the layout's printed numbers and counters and
  did not bisect its arena.
- **The census is the corpus's, not the language's.** A construct with no case in
  `tests/conformance/cases` cannot appear in the class table. My own eight probes found no class the
  corpus did not already have - generics was the only one they reproduced - but eight probes are not
  a census, and the table above should be read as "the corpus's 149", not "the language's".

## Measured, and on what

`80fdd39` (tree `33ab1ef5`), a compiler built from that tree: the catalogue parsed by my own script,
the four UI programs built and run with and without `--count-pushes`, four bisections of
`--arena-bytes`, the four UI test binaries (16 passed, 0 failed), the corpus census over all 550
cases (two commands each), and eight hand-written probes, each run through `yev check` and `yev build`
and then executed where it built.
