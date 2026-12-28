# The formatter

Part [22](spec/22-tooling.md) §22.3 asks for a formatter, and the phase's acceptance sentence is:
"the formatter is idempotent, and a test formats the whole repository and finds no change on the
second pass". That sentence is necessary and not sufficient, because two things pass it and must not.
An identity formatter is idempotent, and a formatter built on the lexer's tokens alone erases every
comment in the repository — the lexer discards them — and then finds no change on the second pass
either, over a repository it has just stripped. So the sentence is held by four assertions, and this
file says what each one is and what it is watched failing against.

## Where it is

`yev::format::format(&Source)` is the whole of it: one pure function, `Result<String, Diagnostic>`,
which reads a file's text and answers the formatted text. It writes nothing.

`yev format --check <file>` says whether the formatter would change the file: nothing on standard output
and exit `0` when it would not, the file's name and exit `3` when it would, and the lexer's own
diagnostic and exit `1` when the file cannot be read at all. Those are three different exit codes on
purpose — an editor has to be able to tell "this file is untidy" from "this file does not lex", and a
`--check` that answered `0` for a file it could not read would be the same defect as a green test over
a file that never compiled.

`yev format --stdout <file>` prints the formatted text and nothing else.

`yev format <file>` writes the formatted text back over the file, and only when there is something to
write. Three guards, and each is a way a formatter can break the file it was asked to tidy: a file it
refuses is never written, so a refusal cannot truncate a program; a file it would not change is never
written, so a second run touches nothing; and the write goes through a temporary file in the same
directory and a rename, so a machine that dies mid-write leaves the old file whole rather than a
program with its second half missing. The temporary carries the old file's permissions, and it is
removed if anything fails before the rename.

The test that holds this reads the file back from disk and compares it with the formatted text instead
of trusting the command's own answer, and it checks that a file with nothing to change keeps its inode,
because equal bytes could also be a rewrite of the same content. A file the lexer refuses is copied,
formatted, and compared byte for byte with the copy it was made from.

## What it changes

Whitespace, and nothing else. Every token is written from its own span, so the text of every token is
the text the source had; a check holds that over the whole repository. The rules are:

- indentation of four spaces per level of `{`, `(` and `[`;
- one statement to a line: a line ends after `;` and after `{`, and a closing `}` starts one, unless
  it closes an expression that continues (`},`, `).field`, `} else {`);
- one space between two tokens that need one, and none where they do not: a call, an index or a macro
  invocation is written against its name (`f(a)`, `t.0`, `one!(1)`) where a keyword is not
  (`if (a)`, `for (x in a)`), and `(`, `[`, `.`, `@`, `&`, `$` are written against what follows them;
- no trailing whitespace, and at most one blank line where the source had one.

It does not re-wrap, align, reorder or renumber anything. That is what makes "the token stream is
unchanged" a check that can hold over every file rather than a hope.

## How comments are kept

The lexer throws comments away. `lexer.rs`'s `skip_trivia` skips `//` to the end of the line and
`/* … */`, and refuses an unterminated block with `YEV1001`; nothing downstream can see one. So the
formatter reads the text a second time, with a scan that skips string and `"""` text literals whole
(inside them `//` is text, not a comment) and closes a block comment the way the lexer does, and it
puts each comment back against a **token**, not against a line:

- a comment that shares a line with the tokens around it is written after the last token before it,
  and ends that line, because a `//` runs to the end of the line and nothing may follow it;
- a comment that stands on its own line is written before the first token after it, at that token's
  indentation;
- a comment after the last token belongs to the end of the file.

Attachment by token is what makes a reflowed line harmless: the comment moves with the token it
belonged to, so there is no position that "cannot be re-attached" and no case in which a comment is
dropped for want of a line to sit on. A file with no comments is not a second path — the attach list
is empty and the same loop runs.

The one case that would lose a comment silently is a scanner that misses it, so there are two
scanners: the formatter's, and a second one in the test that shares no code with it. They are held to
each other on every file, so a comment either of them misses is a disagreement rather than a silent
loss.

## The repository it is held over

Measured on the tree this increment landed in, and pinned in `compiler/tests/format.rs`:

| count | what it counts |
| --- | --- |
| 561 | `.yev` files in the repository, every one formatted in the test |
| 519 | files that carry at least one comment |
| 1355 | comments in those files |
| 23 | files the lexer refuses, all of them conformance cases whose `.err` names the same code |
| 538 | files that format |

The 23 refusals were measured across the whole repository rather than read off the corpus: 23 of 561
refuse, all 23 are corpus cases, and each one has a `.err` sibling naming the code the lexer gave it —
so every one is a fixture that refuses on purpose (a bad exponent, an unterminated string, a reserved
word used as a name) and not a file this formatter cannot read. The set is pinned by name and code, so
a file that starts or stops refusing is a named failure rather than a skip.

## The four assertions, and what each is watched failing against

1. **Every file is walked and the count is asserted** (561), with a refusal named by path and code
   rather than skipped. Watched by adding a `.yev` file, which moves the count and fails the test.
2. **Every comment is kept**: the comment texts found in the input equal those found in the output, in
   order, by the test's own scanner, with the two scanners held to each other and the totals pinned.
   Watched by making the trailing-comment write emit nothing: this assertion fails alone, naming the
   file.
3. **The token stream is unchanged**: same number of tokens, same kind, and the same text under each
   span. Watched by writing `,` where the source had `;`: this assertion fails, naming the file and
   the token.
4. **A badly spaced file comes out different, and then stays.** `fn  f( a:Int64 )->Int64{return
   a;}` must come out as `fn f(a: Int64) -> Int64 {` and the rest of the rules. Watched by making the
   formatter the identity: this assertion fails, and so does `--check`'s case for the untidy file,
   while the other three stay green — which is exactly the failure the plan's sentence alone cannot
   see.

The plan's sentence itself is the fifth check: every file is formatted twice, and the second pass
changes nothing.

## The test writes nothing, and that is deliberate

The repository is formatted in memory. The corpus's `.err` expectations name a line and a column, so a
first pass that wrote its output would move every one of them; the phase's sentence is about the
second pass, and that is what is asserted. "The formatter is idempotent over the whole repository" is
true of this test and would read as though the repository had been rewritten, which it has not.
