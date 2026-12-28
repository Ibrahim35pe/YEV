# The linter

`yev lint <file|dir>... [--allow <code>]... [--deny <code>]...` reads programs the compiler accepts
and reports what its rules find. It does not refuse a program and it does not change one: the exit
code is 0 when the run found warnings and nothing else, 1 when a code was denied or a file could not
be read or checked.

```
warning[YEV7001]: `unused` is bound here and never read in its function
  --> bad.yev:2:9
  |
2 |     let unused = 3;
  |         ^^^^^^
```

## What a severity means

The severity is the word in front of the code: `warning`, `error`, and nothing else changes.

- **warning**: the program runs, the run answers 0, and the reader decides.
- **error**: `--deny <code>` was given, so that code is an error for this run and the run answers 1.
  Nothing about the program changed; the build asked for the code to be treated as one.

The code keeps its identity either way. `YEV7002` is the same lint whether a build denies it or not,
so a report from a strict build and a report from a lenient one name the same thing, and a log from
one is searchable in the other. That is why severity is not part of the code: the code says what the
rule is about, the word says what this run decided to do about it.

## One code space

A lint's code is in `YEV7xxx`, the range this documentation lists beside the lexer's, the parser's,
the checker's, the YIR validator's, the runtime's and the assembler's (`docs/diagnostics.md`). One
space rather than a separate `LINT001` namespace, because a code is a thing a reader searches for:
`YEV7001` in a terminal leads to one row of one table, and a second namespace would be a second place
to look.

## The rules

| Code | What it is about |
| --- | --- |
| `YEV7001` | A name is bound and never read in its function: a `let`, a `var`, a `const` or a `for` item nothing reads. |
| `YEV7002` | A statement follows a `return` in the same block and can never run. Reported once per block, at the first such statement. |

A rule reads the program the checker accepted, not the source text, so a name mentioned in a comment
or in a string is not a read and a name read through a call is. Both rules walk a function's body,
the blocks inside it, and a lambda's body; a name read anywhere in the function counts, which is the
conservative direction: the linter would rather stay quiet than report a binding something reads.

## Silencing a lint

Two ways, and both are held by tests:

- `--allow <code>` silences that code for the run, as many times as it is given.
- `// allow(<code>)` on the line the lint is on, or on the line above it, silences that lint in the
  source. A comment above a declaration covers what the declaration binds, which is why the line
  above counts.

Only a `//` line comment silences a lint, and a comment is what the formatter's own scan finds: the same scan
that keeps every comment when it rewrites a file, held to the lexer's reading by `tests/format.rs`. A
string that happens to contain `// allow(YEV7001)` is a string, on the line above or on the lint's own
line, and it silences nothing. A block comment silences nothing either, even when it names a code:
`/* allow(YEV7001) is how you silence this */` is a note about the form, not a request. Several codes
go in one comment, `// allow(YEV7001, YEV7002)`.

One thing a call does that a reader may not expect: a call's name counts as a read of the binding of
that name, whether the name belongs to a binding or to a function. That is what makes a bound closure
called by its name quiet, and it has a cost - a binding nothing reads whose name is also a function the
same function calls is missed. The miss is the right way round: a rule that reported a call's callee as
unused would be wrong on the ordinary case.

A rule with no way to silence it is a rule people route around: they delete the binding, or the
declaration, to quiet the tool, and the code gets worse. Silence is per code and per line, so the
reader can say "this one is deliberate" without turning the rule off everywhere.

## Which files it reads

A directory is walked by the same function `yev doc` uses: a directory below the root that holds
`CACHEDIR.TAG` is skipped, and a root named on the command line is always walked, so `yev lint .` at the
root of a project with a build in it lints the project and not the build, while `yev lint target` lints
what is in the folder someone pointed it at. The rule is stated in full in `docs/doc.md`.

## What it does not do yet

- Rules over structs, enums, traits, extensions and module-level items. The walk visits a function's
  body and the bodies inside it, and nothing else.
- A project form: `yev lint` takes files and directories, and reads no `yev.toml`, so a rule set is
  the same for every project and cannot be set per project.
- A rule that needs a type: both rules read the tree the parser made, so neither knows what a name
  holds. A rule about a comparison, a conversion or a shadowed type waits for a lint that reads the
  checked program.
