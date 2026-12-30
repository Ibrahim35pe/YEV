# The conformance suite

Every rule the specification states has to be a program that passes or fails in a
stated way. This directory is that contract: `cases/` holds one `.yev` program per
case, and each one is paired with exactly one expectation.

| File | Meaning |
| --- | --- |
| `<name>.yev` | The program. |
| `<name>.out` | The exact standard output of a program that must run. Byte for byte, including a trailing newline. |
| `<name>.err` | The diagnostic a program must be rejected with, as `key: value` lines: `code`, `line`, `column`, `message`. |

A case with no expectation, a case with both, and an expectation with no case are
all failures of the suite itself. The runner is `compiler/tests/conformance.rs`;
continuous integration runs it as its own step, so a red suite is visible as a red
suite.

## What a case is for

A case exists to pin a rule, not to demonstrate a feature. Each one names the rule
it pins in a comment at the top, so a reader can go from a failure to the
specification section that decided it. When a rule changes, the case changes with
it, in the same commit, and the specification part changes too.

**A `.err` is the only thing holding a diagnostic's words.** `compiler/tests/diagnostics_doc.rs`
checks that a code the compiler raises has a row in `docs/diagnostics.md`, that the row's anchor is
there, and that one condition keeps one code; it does not compare the table's message column against
the code. So changing a message is a two-file change - the compiler and the `.err` here - and this
suite is what fails when only the first one changed. Changing the row in `docs/diagnostics.md` fails
nothing, which is a gap rather than a rule.

## Adding a case

1. Write `cases/<name>.yev`, with a comment naming the rule it pins.
2. Run it: `./target/debug/yev run tests/conformance/cases/<name>.yev`.
3. If it must run, save its output exactly as `cases/<name>.out`. If it must be
   rejected, write `cases/<name>.err` with the code, line, column and message the
   compiler reports.
4. Read the expectation before committing it. Generating an expectation from the
   compiler records what the compiler does; the point of the suite is that a person
   agreed that is what the specification says.
5. `cargo test --test conformance`.

## What is not here yet

The suite covers the lexical and syntactic surface of part 06 and the Phase 0
subset. It does not yet cover types, ownership, modules or concurrency, because
those phases have not landed. The requirement-to-case map that says which rules are
pinned and which are still unguarded is the next step, and it belongs in
`docs/spec/conformance/`.
