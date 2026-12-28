# The documentation generator

Part [22](../spec/22-tooling.md) §22.1 lists `yev doc` with the purpose "Generate documentation", and
§22.4 names the tool as the YEV Documentation Engine: API documentation, interface component
documentation and permission requirements. That is all the specification says - no output format, no
flags, no behaviour - and YEV-TOOL-04 says a tool is not complete because its name appears in a table.
So the shape below is this tree's own, and it is stated here rather than left to be read off the code.

## What a page says

One page per source file, named after the file: `point.yev` is `point.md`, and a file found under a
directory keeps its place under that directory, so `lib/point.yev` is `lib/point.md`. A page has a
heading, a line saying what it is, and then its declarations grouped by kind - structs, enums, traits,
functions, in that order - each with the line it is written on, the prose written above it, and its
fields or parameters. A function's signature is written as the source writes it: its type parameters
after its name, its parameters, what it returns, and its `where` clauses - because without the `<T>` a
page introduces a name it never declares, and without the clause a requirement on that name is
invisible exactly where a reader looks for it.

**The walk stops at a cache.** A directory below a root the command was given is not walked when it
holds `CACHEDIR.TAG`, the marker the cache convention defines and the one cargo writes into its build
output. The rule is the marker and not the name: a person may have a source folder called `target`, and
skipping it by name would silently drop their code. A root named on the command line is always walked,
marker or not, so `yev doc target` documents what is in the folder someone pointed it at - and `yev doc
.` at the root of a project with a build in it documents the project rather than the build. `yev lint`
reads directories through the same function, so there is one rule rather than two.

**A page describes what is written.** Every type on it is the type the source writes, printed by the
same function the derive tool uses, not the type the checker inferred, and a type the source does not
write is not printed at all: a function with no return type written has no `->`. The form is the
source's rather than a normalized one: a function type is printed with the parentheses the source put
around its inputs, `(Int64) -> Int64`, because those are inputs and not type arguments, and the page and
`yev metadata` print that same string because they print the same type through the same function. The
test asks both commands for the type of one field and compares them against the source's own text, so
a normalized form on either side fails. The parser requires a
type on every parameter, so a page never meets a parameter without one; the page prints a parameter as
the source writes it, which is a name and its type. The checker's types exist only for a program that checks, and
documentation that changed its source of truth depending on whether a program happens to check would be
worse than documentation that always says what the source says. So a page does not depend on the
program checking, and a reader knows what they are reading.

**A page rests on the parse, not on the check.** A module of a library is a program's worth of
declarations and not a program on its own - it imports other modules, and a file by itself has no other
file - so checking it would refuse exactly the files that most need a page. The generator tokenizes and
parses, and describes the declarations it finds; a file the parser rejects is refused, and a file that
parses but would not check still gets its page, saying what is written.

Prose comes from `///` lines written directly above a declaration, and from nothing else: the lexer
throws comments away, so a declaration has no doc-comment field and none was added to the syntax tree.
The run is read by lines, and three things a person writes decide where it begins and ends. A run
survives the attributes between it and the declaration, so the prose above `@derive(Eq)` is the
struct's, because a declaration's first line is its first attribute's. A `///` that trails a line of
code is not prose, because prose starts its own line. And a blank line ends a run, so two paragraphs
written apart are not merged into one declaration's prose.

## The order, stated

Two runs must make the same bytes, or `--check` reports a difference where there is none. The order is
therefore fixed and not left to the filesystem: files in the order the command's arguments name them, a
directory's files in sorted path order, the declarations of a page in source order inside the fixed
order of kinds, and the index page last. A page's path is the source's path under the deepest directory
the arguments have in common, so two files of the same name in two directories get two pages, and
`compiler/tests/doc.rs` holds both the order and the paths by running the command and reading the index
it wrote.

## The command

`yev doc <file|dir>... [--out <dir>] [--check]` writes a page per source file and, when there is more
than one page, an index that links to each. `--out` names the directory the pages go under and defaults
to the source's own directory. Every page it writes is reported, because a command that produces an
artefact reports what it produced and where (YEV-TOOL-01).

`--check` is the formatter's contract, and it is the same rule rather than a second one: exit 0 when
the pages on disk are what it would write, 3 when they are not - printing the paths that differ - and 1
when a file cannot be read or parsed. It never writes. A check that wrote would be a check that could
not be run twice, and the two tools are read as one rule. One limit, stated rather than left to be
found: `--check` does not detect an **orphan** - a page whose source has been deleted is neither
reported nor removed, because the tool writes what the sources it was given would produce and does not
delete what it did not make. A run that leaves an orphan behind is a run whose output directory needs
cleaning, and the tool does not pretend otherwise.

A refusal does not stop the run. One file a person cannot document is no reason to leave the other five
hundred undocumented, so every page that can be made is made, each refused file is named on standard
error, and the command answers 1 at the end.

## What it covers, measured

Over the repository at this tree: 561 `.yev` files, 521 of them described and 40 refused, plus one
index page - so `yev doc . --out <dir>` writes 522 files and answers 1, because 40 files were refused.
The refusals are the fixtures the parser does not accept, which are written to be parse errors; a file
the parser rejects has no declarations to describe. The test runs the command twice over the whole
repository into two directories, compares every file it wrote byte for byte, and asserts all three
numbers, so a repository that moves says so instead of passing on a smaller set.

## What it does not do yet

Cross-module links: an index links to pages, and a page does not link to the page of a type it names.
Permissions and interface components, which §22.4 names as part of the engine, have no surface in this
language yet. And a page is not a substitute for prose: it carries what the source writes, and the
`///` lines a person wrote above it.
