# The language server's query layer

`yev lsp <file> --at <line:column> (--definition | --references | --completion)` answers one question
about one position in one file, and prints the answer as one line of JSON.

```
$ yev lsp src/main.yev --at 12:9 --definition
{"path":"src/main.yev","question":"definition","answer":{"line":4,"column":6}}
$ yev lsp src/main.yev --at 12:9 --references
{"path":"src/main.yev","question":"references","answer":[{"line":4,"column":6},{"line":12,"column":9}]}
$ yev lsp src/main.yev --at 12:9 --completion
{"path":"src/main.yev","question":"completion","answer":["n","total"]}
```

A question with no answer prints `{"answer":null}`, and a position past the end of the file is an
error with exit code 1.

## The buffer in hand

`--text <file>` answers about the text in that file rather than the file on disk: an editor asks about
what is on the screen, which is not what the file says while it is being typed. It applies to a single
file; a project is read from its own files, so a question about a project's module reads the module.

## The position

`--at` takes a 1-based line and a 1-based **character** column, the convention the compiler's own
diagnostics print, so a position copied from a diagnostic is the position this command takes. The
column counts characters and not bytes: a line with an emoji before the position lands where a person
would point, which a test holds with an emoji written before the name it asks about. A protocol that counts differently converts in one place, at the edge, and not in the
query layer.

## What the answers come from

All three questions are answered from the record `resolve` returns, and nothing else: the scopes,
the ranges they cover, the bindings in each scope with the span of their declaration, the uses with
the scope and the binding each one resolved to, and the items the file declares - its functions and its
types, each with the span of its name and whether it says `pub`. The record is `Option` on the resolver, so a
build that does not ask for it pays nothing.

* **definition** of a use is the declaration of the binding that use resolved to; of a declaration,
  the declaration itself. A name that is a function, a builtin or a case has no declaration in the
  file, and the answer is `null` rather than the use it was asked about.
* **references** is every place the name is read plus where it is declared, in source order. For a
  function or a type that is its declaration and every place its name is written, including the calls. The
  name is the one the position resolved to, so a shadowed name answers with its own binding's places
  and no others: a use before a later binding of the same name answers with the earlier one.
* **completion** is the names the scopes covering the position bind, plus every item the file declares,
  sorted and each once. A name a scope binds is offered only from the line that binds it: the resolver
  refuses a read above the `let` that binds a global just as it refuses one above the `let` that binds a
  block's name, so a name bound after the position is not offered, in any scope. An item is offered
  wherever the question is asked, because a function or a type is readable above the line that declares
  it.

## Why a use before a later binding answers with the earlier one

The record is written as the pass walks, so when a use is reached the scope holds the bindings the
pass has already seen and not the ones below it. That order is what makes a use answer with the
binding in force where it is written. It is held by a test that goes red when the uses are resolved
after the pass, against all the bindings of a scope: the answer then points at the later binding.

## Diagnostics

The server reports what the compiler says about a document, as `textDocument/publishDiagnostics`:

- when the client opens a document, from the text it sent;
- when the client changes one, from the new text;
- when it closes one, as an empty list, so a closed tab leaves no squiggles behind.

A file changed on disk is not watched. Nothing here polls the filesystem: a document the client has open is
the client's, and a document it has not opened is nobody's until a question is asked about it. An editor that
wants a report for a file it has not opened gets one when it opens it.

Each diagnostic carries the protocol's own fields: `range` from the same two conversion functions the answers
use, so a squiggle and an answer cannot disagree about where a position is; `severity` 1 for an error and 2
for a warning; `code` as the stable code string; `codeDescription.href` as that code's anchor in
`docs/diagnostics.md`; `source` as `yev`; and `message` as the message alone - no caret art, no code prefix,
because an editor draws its own range and shows the link. A document that does not parse gets the one error
the parser stopped at rather than an empty list: an empty list would say the file is fine.

A program the compiler accepts is linted as well, and the linter's findings are published beside the
compiler's at severity 2 with their own codes and links: a lint is a hint about a program that builds, not a
reason to refuse one.

## Rename

`renameProvider` with `prepareRename: true`. `textDocument/prepareRename` answers the range of the name under
the cursor and that name as a placeholder, so the editor shows what it is about to change before anything is
typed. `textDocument/rename` answers a `WorkspaceEdit` whose `documentChanges` holds one `TextDocumentEdit`:
the document's URI, the version the edit was computed against, and one edit per place the name is written.
The version is what keeps an editor that has moved on since the request from applying ranges that no longer
mean what they did.

A rename is the references of a name, so the two cannot disagree: the edit's ranges are exactly the ranges
`textDocument/references` answers.

What it refuses, and each refusal says which it is:

- a position that names nothing, including a keyword, a literal and a comment: there is no name there to
  rename
- a new name that is not an identifier, or a word the language keeps for itself: the new name is checked
  before any JSON is written, so a name carrying a quote or a newline never reaches the wire
- a new name that is already live where the old one is used: renaming would change which binding a line
  means, and a rename that silently changes a program is worse than any refusal
- a document that does not check: the resolver runs before the checker, so a file with an unresolved name has
  no record to rename from, and the message says to fix the errors and rename again. This is the case a
  person hits most, because renaming is what one does while the code is half-broken

What it does not do: rename a file, rename a name across modules, or undo part of an edit. A name declared in
another module is answered from this document alone, and a cross-file rename needs the project's whole edit
set, which the server does not build yet.

The compiler's own stages run in order and a later one only sees a program the earlier one accepted, so a
document with a name that does not resolve is published with that one error and nothing else: the checker
never runs on a program whose names are unresolved, which is why an unresolved name looks like the only
squiggle in the file until it is fixed.

Where a value failed to check, the name it was bound to stands for the failure rather than disappearing:
`let x = broken();` and a later `x` is one error at the call, not an undefined name as well.

The limit that follows from the compiler, not from the server: each phase reports one diagnostic and stops, so
a report carries one squiggle at a time today. The next change makes the checker and the linter report
everything they find in one pass, because both can keep going past a bad call or a lint finding; the parser
stays one error at a time, because recovering from a syntax error means guessing what the author meant, and a
wrong guess puts squiggles under code that is fine. Syntax errors one at a time, semantic and lint errors all
at once: a shape a person can predict.

## A buffer that does not parse

A buffer handed over with `--text` that does not compile still answers a completion: the names come from a
scan of the text, every identifier written before the position and every name the buffer binds with `let`,
`var`, `const` or `fn` wherever it is written, and the answer carries `"partial":true`. A file being typed
is not a file that compiles, and an editor asking for a completion there should be told what the scan
found rather than refused. Definition and references have no such answer: they need the record, so a
buffer that does not parse is refused for them.

## Gaps, named

A builtin and a case have no declaration in the file and answer `null`; that is the answer, not a gap.
A type name written in an annotation is a use, in a parameter, a result, a `let`, a struct's field, an
enum's case and the types nested inside them, so a question on it answers with the declaration and a
question on the declaration finds every place the type is written.
A function of another module is offered by completion under the name its own file writes - `greet` - and
not the name the linker gave it, `util::greet`, because `greet` is what a person types.

## A project

A file inside a project - a directory with a `yev.toml` - is answered from the project, because an
imported name is not in the file alone. The target may be the project's directory, with `--file` naming
the module a position is in, or a file inside the project. Every answer names the file it is in, since
the answer to a question asked in one module may be written in another, and `--at` counts the line in the
file asked about. Completion offers another module's items only when they say `pub`, because that is what
another module may reach.

## The server

`yev lsp --stdio [<project-dir>]` speaks the protocol on standard input and output. Without the argument
the server answers about the files the client names; with it, a document inside that project is answered
from the project, and the command line wins over anything `initialize` says.

Framing is `Content-Length` and a blank line, then exactly that many bytes. A header split across writes
is still one frame; two frames in one write are two.

The stated length is refused before the body is read or reserved. A frame stating more than `MAX_FRAME`
bytes - 64 MiB, which holds a source file far larger than a person types and is still a number a hostile
header cannot turn into an allocation - is answered `-32700` naming the length and the maximum, and reading
goes on, because nothing was read that has to be skipped. A frame stating exactly the maximum is read.

An escape that cannot be decoded makes the field it is in read as absent rather than as a guessed
character: a `\u` followed by anything but four hexadecimal digits - a truncated escape, or one whose
digits run into the closing quote - leaves that field unread, and a request whose `method` was in that field
is answered as one with no `method`. A lone surrogate becomes the replacement character.

The methods are `initialize`, `initialized`, `shutdown`, `exit`, `textDocument/definition`,
`textDocument/references`, `textDocument/completion`, `textDocument/didOpen`, `textDocument/didChange` and
`textDocument/didClose`. An unknown request is answered `-32601`; an unknown notification is ignored.
`exit` after `shutdown` is exit 0, without it exit 1.

An id is echoed with the type it arrived with, a number as a number and a string as a string, because a
client matches its answers by that id and a changed type is an answer it never sees.

A request that cannot be parsed is answered, never dropped and never met with silence. A body that is not
JSON, or is JSON without a `method`, is answered `-32700` with a null id and the server keeps reading. A
frame whose `Content-Length` is missing or is not a number cannot be skipped - there is no boundary to skip
to - so the server answers `-32700` with a null id, says why on standard error, and stops reading.

A document's text is what the client sent with `didOpen` and `didChange`, and questions about it are
answered from that text, not from the file on disk: a file deleted under the editor is still answered. In a
project the same holds - the project is built from the client's text for every module it has open and from
disk for the rest, so an unsaved edit in one module is what an answer across modules is about. A
`didChange` that carries a `range` is taken as the whole text anyway, because this server declares full
sync and has no incremental edit model to apply a partial one with. A document the client never opened is
read from disk, and a file that is neither open nor readable is answered `-32803` naming the path and the
error, with the connection left working.

Positions on the wire are a 0-based line and a UTF-16 code-unit character, and the conversion to the
1-based line and character this command answers in is one function each way. A character outside the BMP
counts as two code units there and one character here, and a test holds the difference with an emoji
written before the position it asks about.

## Not built

Nothing is left out of the server's answers that the query layer can answer.
