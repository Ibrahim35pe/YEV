# The test runner

`yev test <file|dir>... [--test <name>] [--filter <text>]` finds the tests under the paths it is given and
runs them.

## What a test is

A function marked `@test` that takes nothing and answers nothing:

```
@test
fn adding() {
    assert(1 + 1 == 2, "one and one");
}
```

`@test` carries nothing (`YEV3171`), and it is refused on a function that takes parameters or answers a
value (`YEV3172`), because the runner calls it with nothing and reads nothing back.

Discovery reads every `.yev` file under each path, leaving `target/` out, and a file with no `@test` simply
contributes nothing. The order is the path order and then source order, so the same suite lists the same way
twice.

## How a test runs

Each test is run on its own: the file is compiled again with a call to that test appended after the
program's own statements, so the program's top-level work happens before every test and no test can see
what another one left behind. A test that needs the program's state gets it, and a test that changes it
changes only its own copy.

The program's own statements are run once before the suite as well, with no test appended. A program whose
statements stop has stopped before the first test, and that is reported once, as the suite failing to
start, with the code and the span - not as every test's failure, which would bury the cause.

## What a run says

One line per test, before it runs, flushed:

```
tests/math.yev:7 test failing ... FAILED
```

The name is written before the test runs, not after, so a run the process cannot survive still leaves the
name of the test that did it as the last line on standard error. Nothing is caught: the evidence is left
and the abort is the operating system's. In this interpreter the commonest such case does not arise, because
recursion is stopped with `YEV4005` rather than by exhausting the stack.

A failure then prints the note that the runner calls the test from an appended line, and the diagnostic the
program produced - its code, its message and the caret under the statement. A frame naming that call says
`<appended>` where a line number would go, because a number the file does not have is worse than a word that
says so:

```
note: the runner calls the test from a line it appends after the file's own text, so a frame naming that call is marked `<appended>`
error[YEV4044]: an assertion failed: one and one is three (at `failing`, line <appended>)
  --> tests/math.yev:8:5
  |
8 |     assert(1 + 1 == 3, "one and one is three");
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The last line counts the run: `1 passed, 1 failed in 2 file(s)`.

Exit codes: 0 when every test passed, 1 when one failed or the suite could not start, 2 for a usage error.

## Choosing what to run

`--test <name>` runs exactly that test. A name two files share is refused and both are listed, because one
name has to be one test and running the first of two would run the wrong one. A name no test has is a usage
error.

`--filter <text>` runs every test whose name contains the text, and says how many it matched - `1 of 2 tests
match `add`` - so a filter that matches fewer than expected is visible rather than quiet.

A path that contains no test at all is a usage error, not a pass: a directory with a typo in it and a suite
that passes look the same from an exit code.

## Not built

No fixtures or setup, no snapshot or golden files, no parallel execution and no watching. There is no
wall-clock timeout either: a test that loops is stopped by the interpreter's own step budget, which is
deterministic, where a clock would turn a slow machine into a flaky failure.
