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

## Not built

The server itself: nothing speaks the protocol over standard input yet, so nothing here handles a
frame, a request id, a shutdown or an exit. The command answers one question per run, which is what
the tests hold and what a person can check by hand.
