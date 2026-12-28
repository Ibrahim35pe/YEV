# Diagnostics

Every error the compiler reports carries a stable code. The code is what the
conformance suite asserts on, what documentation links to, and what a reader can
search for. The first digit is the phase:

| Prefix | Phase | Meaning |
| --- | --- | --- |
| `YEV1xxx` | lex | The text could not be turned into tokens. |
| `YEV2xxx` | parse | The tokens do not form a valid program. |
| `YEV3xxx` | check | The program is well-formed but not correct: names, arity, declarations. Codes in this range are errors, and `YEV3047` is a warning: the program is accepted and runs. |
| `YEV4xxx` | runtime | The program was accepted and failed while running. |
| `YEV6xxx` | assemble | YEV Machine Assembly could not be turned into instructions for the target. |
| `YEV5xxx` | yir | The checked program could not be turned into YIR: a block without one terminator, a value used before it is defined, an operand of the wrong type. |
| `YEV7xxx` | lint | The program was accepted and a rule has something to say about it. Nothing in this range refuses a program; `docs/lint.md` is the tool. |

A rendered diagnostic looks like this:

```text
error[YEV2005]: expected `;` at the end of the `let` statement, found identifier `print`
  --> tests/conformance/cases/missing_semicolon.yev:3:1
  |
3 | print(a);
  | ^
```

A range is used only when the table above says what it is for: a phase or a tool adds its row
before its first code ships, and a range the compiler uses that this table does not name is a defect
in this table. `YEV5xxx` was used by the YIR validator for 36 codes while this table listed six
ranges and not that one; nothing noticed until someone counted what the compiler raises. That is
what the row is for.

## The rules a code follows

1. **A code is permanent.** Once it has shipped, a code is never reused for a
   different message and never renumbered. If a diagnostic is removed, its code
   is retired and stays retired.
2. **A new diagnostic takes a new code.** Adding a code means adding a row here,
   in the same commit.
3. **One condition, one code, within a phase.** Two code paths that report the same
   condition in the same phase share a code. This is not decoration: writing the
   conformance suite found the lexer reporting an unterminated string under two
   different codes, and the fix was to merge them.

   Two codes stay apart only when they differ in something the message cannot carry:
   the position a failure points at, or what the message can name. Every such pair is
   listed in the table below, and a test fails if a new one appears without being
   listed there.
4. **The message is part of the contract.** The conformance suite asserts the
   message as well as the code, so changing a message means changing the cases
   that pin it, deliberately.

A test in `compiler/tests/diagnostics_doc.rs` reads the compiler's own sources
and this file and fails if a code exists in one and not the other, or if a code is
used twice. A row here that no longer exists in the compiler is as much a defect
as an undocumented code.

## Lexical (YEV1xxx)

| Code | Message | Notes |
| --- | --- | --- |
| `YEV1000` | the source file could not be read: `<error>` | Raised by the reader, before any token exists, so it has no position. |
| `YEV1001` | unterminated block comment: this `/*` is never closed with `*/` | The span covers the comment from its opening. |
| `YEV1002` | a number may not end with `.`: write `1.0` instead of `1.` | Part 06: a float needs digits on both sides of the point. |
| `YEV1003` | `<text>` is not a number this compiler can represent | A float literal outside the range of a 64-bit float. |
| `YEV1005` | unknown escape `\<char>` in a string; use `\n`, `\t`, `\r`, `\0`, `\\` or `\"` | Part 06 lists the escapes; anything else is an error. |
| `YEV1006` | unterminated string literal: this `"` is never closed | One code for both ways a string can run out: end of file, or a trailing backslash at the end of the file. |
| `YEV1008` | unexpected character `<char>` | Includes a hint when the character looks like half of `&&` or `\|\|`. |
| `YEV1009` | the source file is not valid UTF-8: part 06 requires every source file to be UTF-8 | Raised by the reader. A file that is not UTF-8 is refused before the lexer sees it. |
| `YEV1010` | `<word>` is a reserved word in YEV, kept for a part of the language that has not been implemented yet; it cannot be used as a name | Part 06 §6.2. Reserving the whole list now means a program cannot use a word that becomes a keyword later. |
| `YEV1011` | a digit separator `_` must sit between two digits | Part 06 YEV-LEX-07. A leading, trailing or doubled `_` is a mistake, not a number. |
| `YEV1012` | `<char>` is not a valid digit in a `<base>` literal | `0b102`, `0o9`, `0x1G`. |
| `YEV1013` | `<prefix>` must be followed by at least one `<base>` digit | `0x` with nothing after it. |
| `YEV1014` | a base-`<n>` literal has no fractional part: write a decimal number instead | `0x1.5`. |
| `YEV1016` | `<name>` is not a numeric type name: a literal suffix must name a numeric type from part 07 | The list is part 07 §7.1. |
| `YEV1017` | `<type>` cannot fix the type of a whole number: name an integer type, or write the literal with a fractional part | A whole-number literal cannot be a `Float32`. |
| `YEV1022` | `<type>` cannot fix the type of a number written with a fraction or an exponent: name Float16, Float32, Float64 or Decimal | A literal with a fractional part cannot be an `Int8`. |
| `YEV1023` | an exponent needs at least one digit, as in `1e10` or `1e-3` | `1e` on its own. |
| `YEV1021` | the value `<value>` is larger than this compiler can hold: integer literals go up to 128 bits | A literal with more digits than a signed 128-bit integer holds. |
| `YEV1024` | `$` is written before a macro's parameter, and here no name follows it | Part 14 §14.2: a parameter is `$` and a name, so a `$` with no name after it writes no parameter. |
| `YEV1018` | unterminated multi-line text: this `"""` is never closed with `"""` | Part 06 YEV-LEX-06. |
| `YEV1019` | a literal suffix needs a numeric type name after `#` | `1#` with nothing after it. |

Retired codes, none of which is reused:

- `YEV1007` is retired: it was the second code for the unterminated string, merged
  into `YEV1006`.
- `YEV1004` is retired: it said an integer literal does not fit in 64 bits. Integer literals are
  now held in 128 bits so that the lowest 64-bit value can be written with a minus
  sign, and the range check happens where the sign is known: `YEV3014`.
- `YEV1015` is retired: the lexer raised it for a value outside its suffix type, but
the lexer cannot see the sign of a literal, so it refused `-128#Int8`. The check
moved to the checker, which sees the sign, and reports `YEV3015`.
- `YEV1020` is retired: it said a value that fits its suffix type is still too
  large for this compiler. That is the same condition as `YEV3014`, and one condition gets one
  code, so `YEV3014` reported both.
- `YEV1025` is retired: it refused `sealed` outright while one file was one unit and there was no
  module system to seal against. Part 05 §5.3 builds modules, so `sealed` is a rule of the module
  system now rather than a refusal, and the part says so where it states it.
- `YEV2011` is retired: it refused the trait form of `extension` while `trait` was not built. Phase 4 builds `trait`, so `extension Type: Trait` is an implementation now, and a missing trait name is `YEV2013`.
- `YEV2003` is retired: it refused a call whose callee was not a name, because the language had no function values. Phase 4 gives a function a value and a type, so a field, a position or a parenthesised expression is called the same way a variable is, and the type of the callee decides whether it can be called (`YEV3058`).
- `YEV3008` is retired: it refused a call through a variable, because the language had no function values. Phase 4 gives a function a value and a type, so a call through a variable is checked by its type (`YEV3056`) and the resolver no longer decides it.
- `YEV3014` is retired: it refused a literal outside the 64-bit range this compiler
  used to hold. Phase 2 widened the compiler's integers to 128 bits, so that condition
  is gone; a literal that does not fit the type it takes is `YEV3015`, and a magnitude
  beyond a signed 128-bit integer is `YEV1021`.

## Syntactic (YEV2xxx)

| Code | Message | Notes |
| --- | --- | --- |
| `YEV2001` | only a variable can be assigned to; this expression is not a variable | The left side of `=` must be a name. |
| `YEV2002` | this block is never closed: `{` has no matching `}` | The span points at the opening brace. |
| `YEV2004` | expected an expression, found `<token>` | |
| `YEV2005` | expected `<what>`, found `<token>` | The general expectation error: a statement's `;`, a declaration's name, a closing bracket. |
| `YEV2006` | expected `<what>`, found `<token>` | Used where the expectation has no better description than the token itself. |
| `YEV2007` | expected a type name, found `<token>` | Part 07: a declaration, a parameter, a result or a conversion names a type, and a type begins with a name. |
| `YEV2008` | expected a pattern, found `<token>` | A `when` takes a pattern: a case with its bindings, a name, or `_`. |
| `YEV2009` | a call through a value takes its arguments in order: a function type has no parameter names to fill | A call whose callee is a field, a position or a parenthesised expression is a call through a function value, and a function type names its parameters' types, not their names. |
| `YEV2010` | an `extension` names the type it adds methods to, such as `extension Int64` | Part 09 §9.1 YEV-OBJ-11: the type comes before the block, and it is a name. |
| `YEV2013` | an `extension Type: Trait` names the trait it implements | Part 09 §9.1 YEV-OBJ-10: the trait comes after the colon, and it is a name. |
| `YEV2015` | `<key>` is not a key this compiler reads: `yev.toml` declares `name` and `entry`, and a key it does not use is a promise nobody keeps | Part 05 §5.6: a manifest key this build does not honour is refused rather than accepted and ignored. |
| `YEV2016` | cannot read `<path>`: `<reason>`; a project is a directory with a `yev.toml` in it | Part 05 §5.6: a directory without a readable manifest is not a project. |
| `YEV2017` | a line of `yev.toml` is `key = "value"` | Part 05 §5.6: the manifest is read one `key = "value"` line at a time. |
| `YEV2019` | `<key>` takes a value in double quotes, as in `<key> = "..."` | Part 05 §5.6: a value is quoted text, and an unquoted one is not a value this reader understands. |
| `YEV2018` | `yev.toml` declares no `name` | Part 05 §5.6: a project has a name, and it has no default. |
| `YEV2020` | `yev.toml` declares no `entry`, so the build does not know where to start | Part 05 §5.6: a project says where it starts, and it has no default. |
| `YEV2022` | `yev.toml` declares `<key>` twice, and a key written twice is refused rather than the later line winning | Part 05 §5.6: the manifest is read once, and a repeated key is not a value chosen by position. |
| `YEV2023` | `<name>` is not a package name: a name starts with a letter and holds letters, digits, `-` and `_` | Part 05 §5.6: a package name is checked before anything is built from it, so `""` and `9 bad!` are refused rather than carried into a build. |
| `YEV2021` | `pub` is written before a declaration, and this is not one | Part 05 §5.6: `pub` is what another module may reach, so it is written before a `fn`, `struct`, `enum`, `trait` or `extension` and before nothing else. |
| `YEV2024` | `entry` is `<path>`, which is not a path inside the project: it is written relative to `yev.toml` and does not climb out of the project | Part 05 §5.6: the entry is relative to the manifest, and an absolute path or a `..` is refused before anything is built from it. |
| `YEV2031` | `entry` is `<path>`, and the build starts from a module under `src/` | Part 05 §5.6: a module is a file under the source root, so an entry outside `src/` names no module. |
| `YEV2032` | `entry` is `<path>`, and a module is a `.yev` file under `src/` | Part 05 §5.6: only a `.yev` file is a module. |
| `YEV2027` | `entry` names `<path>`, and there is no such file in the project | Part 05 §5.6: an entry that names no file is a build that cannot start, and it is reported where the manifest is read. |
| `YEV2028` | `<file>` is not a module: a module's file name is a plain identifier, so `b.c.yev` is not the module `a.b.c` | Part 05 §5.6: the dots in a module name are directories, so a dot in a file name would give one name two files. |
| `YEV2029` | cannot read the directory `<path>`: `<reason>` | Part 05 §5.6: the source tree is read to find the modules, and a directory that cannot be read is a build that cannot start. |
| `YEV2030` | `<name>` is not a module name: a module name is a chain of plain identifiers, as in `domain.User` | Part 05 §5.6: a name is a chain of identifiers, so an empty part, a separator or a `..` never becomes a path. |
| `YEV2033` | `<module>` imports `<name>`, and no module of this project answers to that name | Part 05 §5.6: an import names a module of the project, and one that names nothing is refused before anything is resolved through it. |
| `YEV2034` | a cycle between modules: `<chain>`; a compiler that read the files in whatever order it found them would answer differently from one that read them in another | Part 05 §5.6 YEV-FILE-07: a chain of imports that comes back to where it started is refused, with the chain named. |
| `YEV2035` | `<path>` is a symbolic link, and a module is a file: a link can answer to a name outside the project, or to many names at once | Part 05 §5.6: the source tree and the entry are read as files, so a link is refused rather than followed; `src/a/loop -> src` would give one file a name for every turn of the loop. |
| `YEV2014` | a hint such as `inline` is written before a `fn` declaration | Part 08 §8.4: the hints are written before a `fn`, and one written before anything else names nothing. |
| `YEV2012` | an `extension` holds `fn` declarations, and this is something else | An `extension` body is a list of methods and nothing else. |
| `YEV2040` | `<module>` has a statement at the top level, and only the entry module `<entry>` runs: a module is declarations | Part 05 §5.6: a module holds declarations, and the program is what the entry module runs. |
| `YEV2041` | the entry module `<entry>` is not one of the project's modules | Part 05 §5.6: the build starts from a module the project holds. |
| `YEV2046` | `sealed` is written before a `trait`, and this is not one | Part 09 YEV-OBJ-14: `sealed` says who may implement a trait, so it is written before a `trait` and before nothing else. |
| `YEV2047` | the module `<path>` could not be read: `<reason>` | Part 05 §5.6: every module of the project is read before it is parsed, and one that cannot be read is named. |
| `YEV2048` | an attribute is written before a function or a type declaration that reads it, and this one is written where nothing reads it | Part 14 §14.1: an attribute applies to a declaration that reads it, so one written anywhere else, before a statement, a field or a closing brace included, is refused rather than carried where nothing reads it. |
| `YEV2049` | an attribute's argument is a text between double quotes or a name | Part 14 §14.1: the argument is the message a use of the name is refused with, or the name of a comparison to generate, so it is a text or a name and not an expression. |
| `YEV2044` | a macro's parameter is written `$name`, and here the name has no `$` | Part 14 §14.2: a parameter is written with the `$` that marks it, so a bare name would be read as something else. |
| `YEV2045` | a macro is called by its name, so `!` follows a name | Part 14 §14.2: a macro call is a name and `!`, so an expression followed by `!` names no macro. |
| `YEV2037` | two sources answer to the module name `<name>`, and a name resolves to one file | Part 05 §5.6: a name resolves to one file, so two sources with one name are refused before an order is decided. |
| `YEV2038` | `entry` names `<path>`, and it is not one of the project's modules | Part 05 §5.6: the build starts from a module the project holds, and an entry file that is not under the source root is not one of them. |

## Static checks (YEV3xxx)

| Code | Message | Notes |
| --- | --- | --- |
| `YEV3122` | `<name>` is declared in `<module>`, and it does not say `pub`: what a module exports is what says `pub` | Part 05 §5.6 YEV-FILE-08: another module reaches only what says `pub`. |
| `YEV3123` | `<trait>` is sealed, and it is implemented in `<module>` rather than in `<module>`, the module that declares it | Part 09 YEV-OBJ-14: a sealed trait is implemented only where it is declared. |
| `YEV3125` | `import <module>` names another module, and a file on its own has no other file: a project is built with `yev run <dir>` | Part 05 §5.6: an import resolves in a project, and a single file has no other file to resolve against. |
| `YEV3126` | `<name>` is a method of an extension declared in `<module>`, and that extension does not say `pub` | Part 05 §5.6 YEV-FILE-08: a method of a private extension is reachable only where it is declared. |
| `YEV3131` | `spawn` takes a function that takes nothing, and `<type>` is not one | Part 13 §13.4: a task is a call with no arguments, so its body takes none; the value the body answers is the task's result (§13.4.3). |
| `YEV3134` | `cancel` asks a `Task` to stop, and `<type>` is not one | Part 13 §13.4: `cancel` takes the value `spawn` answered. |
| `YEV3135` | `await` waits for a `Task`, and `<type>` is not one | Part 13 §13.4: `await` takes the value `spawn` answered. |
| `YEV3133` | `<type>` cannot be compared: a task names a place in the queue, and the queue changes under it | Part 13 §13.4: a `Task` has no equality, and the reason is the queue rather than a function's, which is what `YEV3057` says. |
| `YEV3137` | a `TaskGroup` is a handle to a set of tasks, and it stays in the scope that owns it: it is not passed, returned, stored in a field, an element or a type argument, captured by an anonymous function, or compared | Part 13 §13.4.7: a copy of a group handle would be a second owner of the same members, so `cancel_group` from the copy would stop another scope's members. |
| `YEV3138` | `<callee>` takes a `TaskGroup`, and `<type>` is not one | Part 13 §13.4.7: `spawn_in`, `join_group`, `cancel_group` and `group_live` take the value `group` answered. |
| `YEV3139` | `spawn_in` takes a function that takes nothing, and `<type>` is not one | Part 13 §13.4.7: a member is a call with no arguments, exactly as a task is (`YEV3131`). |
| `YEV3142` | `channel` makes a `Channel<T>`, and the type of the values it carries is written where it is made: `let queue: Channel<Int64> = channel(2);` | Part 13 §13.5.7: a channel carries one type, and a channel nobody can name the type of is one nobody can receive from. |
| `YEV3143` | `<callee>` works on a `Channel<T>`, and `<found>` is not one | Part 13 §13.5.7: `send`, `receive` and `close` take a channel, and nothing else. |
| `YEV3144` | `stream` makes a `Stream<T>`, and the type of the values it carries is written where it is made: `let inbox: Stream<Int64> = stream(queue);` | Part 13 §13.5.9: a stream carries the type its channel carries, so a stream written without one is a stream nobody can read a value out of. |
| `YEV3145` | `<callee>` works on a `Stream<T>`, and `<found>` is not one | Part 13 §13.5.9: `next` reads a stream; the checker refuses a value that is not one, so this is a program that was not checked. |
| `YEV3146` | `stream` reads from a `Channel<T>`, and `<found>` is not one | Part 13 §13.5.9: a stream is made from a channel, so a value that is not one is refused where the stream is made. |
| `YEV3147` | `stream` reads `<type>` from its channel, and this one is written `Stream<<type>>`: a stream carries the type its channel carries | Part 13 §13.5.9: the written type is what the program reads out of the stream, and it is the channel's type, so a written type that disagrees with the channel's is refused rather than narrowing the stream. |
| `YEV3150` | `@<name>` is not an attribute this language has, and the ones it has are `deprecated`, `derive` and `reflect`; an attribute nobody reads is a comment that looks like a rule | Part 14 §14.1: the registry of standard attributes is closed, so a name the language does not know is refused where it is written rather than carried and ignored. |
| `YEV3151` | `@deprecated` carries the message a use of the name is refused with, written between the parentheses: `@deprecated("<message>")` | Part 14 §14.1: the message is what a use of the function's name is refused with, so an attribute without one says nothing. |
| `YEV3152` | `<function>` is deprecated: `<message>` | Part 14 §14.1: YEV writes no warnings, so a deprecation is a refusal at every use of the name, which carries the message the attribute names. |
| `YEV3153` | `@<name>` is written twice on one declaration, and an attribute written twice is the same attribute written twice | Part 14 §14.1: an attribute is written once on a declaration, whether or not writing it twice would have said the same thing twice. |
| `YEV3154` | `@derive` names the comparison it generates, and the one this subset generates is `Eq`: write `@derive(Eq)` | Part 14 §14.4: the registry of derivations is closed, so a comparison the language does not generate is refused where it is written rather than generated as something else. |
| `YEV3157` | `@<name>` is written on `<the kind it belongs to>`, and this one is written on `<the other kind>`: an attribute that applied to the other kind would say nothing about this declaration | Part 14 §14.1: each attribute in the registry belongs to a kind of declaration, so one written on the other kind is refused rather than read as if it applied. |
| `YEV3156` | `YEV3156` is retired | It refused a second `@derive(Eq)` on one type with a message of its own. The one rule for a duplicate attribute, `YEV3153`, now covers every attribute in the registry, so the case is refused there and this number is retired rather than reused. |
| `YEV3158` | `@reflect` carries nothing between its parentheses: what it asks for is the type it is written on | Part 14 §14.3: `@reflect` asks for the description of its own declaration, so an argument would be a rule nothing reads. |
| `YEV3160` | `<name>!` is a macro call, and `<name>` is not a macro this program declares | Part 14 §14.2: the registry of macros is the program's own declarations, so a call that names none is refused rather than left in the tree. |
| `YEV3161` | `<name>!` passes `<n>` arguments and the macro takes `<m>`, one for each of `<parameters>` | Part 14 §14.2: a template writes one parameter per argument, so the two counts are the same count. |
| `YEV3162` | `<name>!` expands into itself past `<n>` levels: a macro that reaches itself has no end, so the expansion stops here | Part 14 §14.2: expansion is bounded, so no source text makes the build run for ever. |
| `YEV3163` | `<builtin>` cannot stand in a macro's body: a macro is a rewrite of the source, so it may not carry a handle, a wait or the clock | Part 14 §14.2, YEV-META-03: a rewrite that carried a file, a channel or a clock would hide that effect at every call site, and the build may not reach the machine's files. |
| `YEV3164` | this program expands more than `<n>` macro calls, and the expansion stops there rather than running for ever | Part 14 §14.2: the number of expansions a program may make is bounded, so the build has a limit on the work a macro can ask for. |
| `YEV3165` | `<name>` is declared as a macro twice, and one name is one rewrite | Part 14 §14.2: a call names one macro, so a name declared twice would leave the choice to the compiler. |
| `YEV3166` | a bracket literal where a map is wanted is a map of no entries, and a map with entries is written as pairs | Part 07 §7.2: a bracket literal takes its type from the place it is written in, so `[]` where a `Map<K, V>` is wanted is a map of no entries; a map with entries has its own literal, `[key: value, ...]`, and a bracket literal of plain values in that place would be a list of pairs read as a map. |
| `YEV3167` | a program declares a function named `main` | Part 05 §5.6: a program's entry point is its top-level statements, and a `main` function is never called, so a program that declares one claims an entry point it does not have, and one made of nothing but that function would run to completion and print nothing. |
| `YEV3148` | `<callee>` runs a function, and `<type>` is not one | Part 13 §13.5.10: `with_timeout` runs its operation as a task body, so a value that is not a function has nothing to run. |
| `YEV3149` | `<callee>` runs a function that takes nothing, and this one takes `<count>` | Part 13 §13.5.10: the operation runs as a task of its own, and a task body takes nothing (§13.4.1), so a function with parameters is refused where it is written. |
| `YEV3140` | `<callee>` may suspend, and a call that may suspend is a statement of its own: a task suspends between statements, so the value it answers has nowhere to go inside a bigger expression | Part 13 §13.5.2: a call to a function that may suspend pushes a frame, and the frame below resumes at the statement after the call. |
| `YEV3141` | `<callee>` may suspend, and `<why>`: a call that may suspend pushes a frame, and a body keeps one when it is a task body or is declared `async` | Part 13 §13.5.1: the keyword is not the test, because a body that waits makes its function one of these. The reason names what to change: the program's own statements keep no frame, and a call through a value is one the checker cannot follow, so the declaration says `async`. |
| `YEV3132` | `join` waits for a `Task`, and `<type>` is not one | Part 13 §13.4: `join` takes the value `spawn` answered. |
| `YEV3127` | `<name>` says `pub` and its signature names `<type>`, which does not say `pub`: what a module exports is what says `pub`, and a public signature is part of what it exports | Part 05 §5.6 YEV-FILE-08: a public signature names only reachable types, refused where it is written. |
| `YEV3136` | `read_bytes` is given something that is not a `String` | Part 20 §20.5: `read_bytes` reads the file a `String` names, so a call with another type is refused when the program is checked rather than when it runs. |
| `YEV3128` | `text_length` counts the bytes of a `String`, and `<type>` is not one | Part 09 §9.4: `text_length` counts the bytes of a text, so the checker refuses any other value before the program runs. |
| `YEV3129` | `text_slice` takes a `String` and two whole numbers, and `<type>` is not one | Part 09 §9.4: a slice is cut from a `String`, so its first argument is one. |
| `YEV3168` | `int_text` writes the digits of an `Int64`, and `<type>` is not one | Part 09 §9.4: `int_text` answers the decimal digits of an integer, so the checker refuses any other value before the program runs. Its magnitude is taken as an unsigned value, so the whole range converts, the smallest `Int64` included. |
| `YEV3169` | `float_text` writes the digits of a `Float64`, and `<type>` is not one | Part 09 §9.4: `float_text` answers the decimal form of a float, so the checker refuses any other value before the program runs. |
| `YEV3170` | `float_parse` given something that is not a `String` | Part 20 §20.2: a text is parsed to a `Float64`, so the argument is a text. The refusal names the type it found. |
| `YEV3130` | `text_byte` reads one byte of a `String`, and `<type>` is not one | Part 09 §9.4: `text_byte` reads the byte of a text, so the checker refuses any other value before the program runs. |
| `YEV3117` | `<module>` imports `<module>`, which is not one of the modules being linked | Part 05 §5.6: the linker is handed the project's modules in order, and an import of anything else is the build being wired wrong rather than a program's mistake. |
| `YEV3118` | `<module>` takes `<name>` from `<module>`, and that module declares nothing by that name | Part 05 §5.6: a selective import names what it brings, and a name the other module does not declare is refused. |
| `YEV3119` | `<name>` arrives twice in `<module>`, and a name that arrives twice is refused rather than resolved by order | Part 05 §5.6 YEV-FILE-09: two imports bringing one name are refused. |
| `YEV3120` | `<qualifier>` names two modules in `<module>`, and a qualifier that arrives twice is refused rather than resolved by order | Part 05 §5.6 YEV-FILE-09: two modules written under one name are refused. |
| `YEV3121` | `<name>` arrives from another module and is also declared in `<module>`, and a name that arrives twice is refused rather than resolved by order | Part 05 §5.6 YEV-FILE-09: an imported name that the module also declares is refused rather than one of them winning. |
| `YEV3002` | parameter `<name>` appears twice in `<function>` | |
| `YEV3003` | cannot assign to `<name>`: no variable with that name is declared | |
| `YEV3004` | `return` can only be used inside a function | |
| `YEV3005` | undefined variable `<name>` | |
| `YEV3006` | function `<callee>` takes `<n>` but `<m>` were given | |
| `YEV3007` | `<callee>` takes `<n>` but `<m>` were given | The same check for a call whose callee is not a known function. |
| `YEV3009` | unknown function `<callee>` | |
| `YEV3010` | cannot assign to `<name>`: it was declared with `let`, which binds a name once; declare it with `var` to let it change | Part 06 YEV-LEX-11, Q-01. The message names the fix. |
| `YEV3011` | cannot assign to `<name>`: a parameter is bound once by the call; declare a `var` of your own to change it | Part 08 §8.1. A parameter is bound once, so it gets its own code and its own message. |
| `YEV3012` | cannot assign to `<name>`: it was declared with `const`, which binds a name to one value | Part 06 YEV-LEX-10. |
| `YEV3013` | `<name>` is a `const`, so its value has to be a literal: a value computed when the program is compiled arrives with the type system | The constant-expression evaluator is part of Phase 2. |
| `YEV3015` | the value `<value>` does not fit in `<type>`, which holds `<range>` | Part 06 YEV-LEX-07: a suffix fixes the type, so the value has to fit it. Raised by the checker, because the sign of a literal is a separate token and only the checker knows whether the value being typed is the literal or its negation: `-128#Int8` fits, `128#Int8` does not. |
| `YEV3016` | expected `<expected>`, found `<found>` | Part 07. The type checker's one message for a value in a place that wants another type: a declaration, an assignment, an argument, a result, an operand or a condition. It always names both types. |
| `YEV3017` | `<name>` is not a type | A type name that part 07 §7.1 does not list. |
| `YEV3019` | `-` cannot be applied to `<type>` | Negation is for a signed number; an unsigned type has no negative values. |
| `YEV3020` | `<operator>` cannot be applied to `<type>` and `<type>` | The two operands are not a pair the operator is defined for, which includes two different numeric types: YEV converts a number only where the program says so, with `as`. |
| `YEV3021` | the type of `<what>` has to come from somewhere: write the type it is | `none` and the halves of a `Result` take their type from the context; where there is no context, the program writes the type. An empty bracket literal is a list, a set or a map of no entries according to the type its place wants, so where nothing wants one the message names the literal rather than one of the three, which it used to call an empty list. |
| `YEV3022` | `??` needs an optional value on its left, and `<type>` is not optional | The fallback unwraps an optional or a `Result`. |
| `YEV3023` | `print` cannot write a value of type `<type>`: a program prints a number, a `Bool` or a `String` | An optional and a `Result` are not text: a program unwraps one before printing it (part 07 YEV-TYPE-05). |
| `YEV3024` | `<name>` declares `-> <type>` but can reach its end without a `return` | A function that promises a value returns one on every path. |
| `YEV3025` | `as` converts between numeric types, and this converts `<from>` to `<to>` | Part 07 §7.6: the two conversions are between numbers. |
| `YEV3026` | `Decimal` is part 07's exact decimal type, and this compiler does not implement it: its arithmetic arrives with the back end | Part 07 §7.8 records the gap. |
| `YEV3027` | `<name>` takes `<n>` type argument, and this has `<m>` | `Option` takes one type argument and `Result` takes two; a type that takes none takes none. |
| `YEV3030` | type `<name>` is declared more than once | One name for a `struct`, a `record` and an `enum` is one name: two declarations with it are a collision. |
| `YEV3031` | case `<name>` appears twice in `<enum>` | An enum is a closed set, so a case that appears twice is one case with two declarations. |
| `YEV3032` | field `<name>` appears twice in `<type>` | One field list names a field twice: in a struct, in a record, or in an enum case. |
| `YEV3033` | `break` and `continue` leave a loop, and this is not inside one | Part 10 §10.3. The interpreter refuses it as well (`YEV4019`). |
| `YEV3034` | `<name>` is bound twice in one pattern | `when Both(value, value)` would bind one name to two fields. |
| `YEV3035` | `<type>` is not something a `for` loop can walk: it walks a `List<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` and a `Range` | Part 10 §10.3: a map is walked over its keys. |
| `YEV3036` | this arm can never run: an earlier arm already matches every value it could | Part 10 YEV-FLOW-03: an arm after a wildcard, or a case an unguarded arm has already matched. |
| `YEV3037` | `<name>` is not a case of `<type>` | The pattern names a case the matched enum does not declare. |
| `YEV3038` | case `<name>` carries `<n>` fields, and this pattern names `<m>` | A pattern names one binding per field the case carries. |
| `YEV3039` | this `match` does not cover `<type>`: it has no arm for `<cases>` | Part 10 YEV-FLOW-01. A guarded arm covers nothing, because its guard may fail. |
| `YEV3040` | `len` counts the values in a `List`, an `Array`, a `Map` or a `Set`, and `<type>` is not one | A range is not a list: `len(range(0, 3))` is refused. |
| `YEV3041` | `<name>` is a case of more than one enum, so the type it builds has to come from somewhere: write it, as in `let x: <enum> = ...` | Two enums may declare the same case name; the context or an annotation settles which one is meant. |
| `YEV3042` | `<type>` has a field `<name>`, and this does not fill it | A construction by field name fills every field. |
| `YEV3043` | `<name>` is a builtin, so it cannot also name a function, a type or a case | Part 09 §9.1. `print`, `some`, `ok`, `err`, `range` and `len` are the builtins, and one name cannot be both in the same call. |
| `YEV3044` | `<type>` takes `<n>` values, and this gives `<m>` | A construction in order gives one value per field. |
| `YEV3045` | `<type>` has no fields | A field is read from a value that is not a struct or a record. |
| `YEV3046` | `<type>` has no field `<name>` | The field does not exist, in a construction or in a read. |
| `YEV3047` | case `<name>` is matched twice in this `match`; only a guard tells the two arms apart | **A warning, not an error** (part 10 YEV-FLOW-03). The program is accepted and runs. The pair that warns is a guarded arm followed by an unguarded one for the same case: two guarded arms for one case leave the case uncovered, which is `YEV3039`. |
| `YEV3048` | `<type>` is given the field `<name>` more than once | A construction by field name names each field once. The declaration-side duplicate is `YEV3032`. |
| `YEV3049` | `<type>` has `<n>` values, and this reads position `<i>` | A tuple, or an array whose length is known, read at a position it does not have. The array's position is a number in the source, so the checker compares it with the length. |
| `YEV3051` | this array holds `<n>` values, and this gives `<m>` | An `Array<T, N>` is built by a literal of exactly `N` values. |
| `YEV3052` | `Array` needs a length: write `Array<T, N>` with a whole number of values | Part 07 §7.2. |
| `YEV3053` | `<type>` cannot be read by position | Only a `List<T>`, a `Vector<T>` or an `Array<T, N>` is indexed. |
| `YEV3054` | `<type>` cannot be a key: a key's equality has to hold for the value itself, and its value cannot change | Part 07 YEV-TYPE-15 and §7.9: a float is not a key because `NaN` is not equal to itself, and a collection is not a key because its value changes. |
| `YEV3055` | `<name>` needs `<wanted>`, and `<type>` is not one | `get`, `has`, `keys` and `values` each take the container they can read. |
| `YEV3056` | `<name>` is `<type>`, and only a function can be called | A call through a variable is a call through a function value; the variable's type says whether it is one. |
| `YEV3057` | `<type>` cannot be compared: a value that holds a function has no equality | Part 07 §7.9: a function has no equality, so `==` and `!=` are refused instead of answering `false`. A struct, an enum, a tuple, a list or an optional that holds a function is refused the same way, because comparing it compares its parts. |
| `YEV3058` | this call is on `<type>`, and only a function can be called | A call whose callee is a field, a position or a parenthesised expression: the expression's type says whether it is a function. |
| `YEV3059` | this call takes `<n>` but `<m>` were given | The same check as `YEV3007`, for a call whose callee is not a name, which cannot name the function's arity. |
| `YEV3060` | `extension` adds methods to a type, and `<name>` is not one | Part 09 §9.1: the type has to be a builtin type, a struct, a record or an enum the file declares. |
| `YEV3061` | `<method>` needs a receiver: its first parameter is the value the method is called on, of type `<type>` | YEV-OBJ-11: the receiver is the first parameter, so a method with no parameters has nothing to be called on. |
| `YEV3062` | the first parameter of `<method>` on `<type>` is the value the method is called on, so it is `<type>`, and this one is `<other>` | YEV-OBJ-11: a method of `Int64` takes an `Int64` first, so the dot has a value of the type it extends. |
| `YEV3063` | method `<method>` on `<type>` is declared more than once | YEV-OBJ-13: one type declares one method of a name, so a call has one answer. |
| `YEV3064` | `<type>` has no method `<name>` | YEV-OBJ-12: a method call resolves against the type of the value it is written on, and a type with no candidate is refused before the program runs. |
| `YEV3065` | `<trait>` declares `<method>`, and `<type>` does not implement it | Part 09 §9.1 YEV-OBJ-10: an implementation gives every method the trait declares, checked where the implementation is written. |
| `YEV3066` | `<trait>` declares `<method>` with one signature, and this implementation writes another | YEV-OBJ-10: the signature is the trait's, with `Self` standing for the implementing type. |
| `YEV3067` | `<type>` already implements `<trait>`, and one type implements a trait once | YEV-OBJ-13: a second implementation would leave two answers for one call. |
| `YEV3068` | `<trait>` does not declare `<method>`, so `<type>` cannot implement it | YEV-OBJ-10: an implementation gives the trait's methods and nothing else; a method the type wants for itself is an inherent `extension`. |
| `YEV3069` | two traits give `<type>` a method called `<method>`, and `<type>` declares none of its own: the call would have no one answer | YEV-OBJ-12: an ambiguity is refused rather than settled by declaration order. An inherent method of that name settles it, and then it is the one called. |
| `YEV3070` | `<name>` is not a trait the file declares, and `extension <type>: <name>` implements one | YEV-OBJ-10: an implementation names a trait that exists. |
| `YEV3071` | trait `<name>` is declared more than once | YEV-OBJ-09: a trait is declared once, so an implementation names one set of methods. |
| `YEV3072` | `<name>` copies a range of a `List`, a `Vector` or an `Array`, and `<type>` is not one | Part 07 §7.2: `subsequence` is the copy of a range, and only a sequence has a range to copy. |
| `YEV3073` | `<name>` appears in no parameter of `<function>`, so a call has nothing to infer it from | Part 07 §7.4 YEV-TYPE-17: a call infers its type arguments from its arguments, so a parameter that appears in no argument type makes every call impossible, and the declaration is the defect. |
| `YEV3075` | `<name>` in `<function>` is settled by no argument, so the call cannot name the type it wants | YEV-TYPE-17: the guard behind `YEV3073`, for a call that reaches the checker with a parameter no argument settled. |
| `YEV3076` | `extension` adds methods to a type a value can have, and `<name>` is a type that takes arguments: write the arguments, or extend the type a value of it has | Part 09 §9.1 YEV-OBJ-11: an `extension` names a type a value has, and `List` on its own is not one. |
| `YEV3077` | a method cannot be generic yet: a generic function is a declaration of its own, and a method that takes type parameters arrives with the rest of the function surface | Part 09 §9.1: methods are built before generic methods, and the refusal says so rather than reporting the type parameter as an unknown type. |
| `YEV3078` | `<name>` cannot be compared: a type parameter has equality only when a `where` clause grants it, and `where` is not built yet | Part 07 §7.9 YEV-TYPE-13 with §7.4 YEV-TYPE-18: nothing is known about a parameter until a clause says so, and the message names that rather than blaming a function the type does not hold. |
| `YEV3079` | `<name>` has a type parameter, so it is not a value: its type comes from a call, and a value has one type | Part 07 §7.2 with §7.4 YEV-TYPE-17: a generic function's type is settled per call, so the name alone cannot be a function value. |
| `YEV3074` | `<name>` in `<function>` is `<type>` in one argument and `<type>` in another | YEV-TYPE-17 and YEV-TYPE-22: two arguments that settle one parameter on two types is refused rather than settled by argument order, and the message names the parameter beside the function it belongs to. |
| `YEV3080` | `<type>` does not satisfy `<trait>`, and `<function>` needs it for `<parameter>` | Part 07 §7.4 YEV-TYPE-18: a `where` clause is discharged at the call site, where the type is known; the type that would be bound is named, the trait, the function that asked and the parameter it asked about. |
| `YEV3081` | `<name>` is not a type parameter of `<function>`, so `where` cannot constrain it | YEV-TYPE-18: a clause constrains a parameter the declaration introduces, and a clause on any other name constrains nothing. |
| `YEV3082` | `<name>` is not a trait the file declares, and a `where` clause names one | YEV-TYPE-18: a clause grants a trait's methods, so it has to name a trait. |
| `YEV3083` | `<name>` already has a `where` clause, and a parameter is constrained by one trait | YEV-TYPE-18: a clause constrains a parameter to one trait in this phase; relating parameters and naming associated types arrive with the rest of the type engine (§7.7). |
| `YEV3084` | `<name>` is a type the language already has, so it cannot name a type parameter | Part 07 §7.4 YEV-TYPE-16: a body reads a type parameter's name as a type, so a parameter named after a type the language has would silently mean that type. |
| `YEV3085` | `<name>` is declared twice as a type parameter of `<function>`, and one name binds one type | YEV-TYPE-16: one declaration introduces one parameter per name. |
| `YEV3086` | `<trait>` takes `<n>` type arguments and this clause gives `<m>` | Part 10 §10.3 with part 07 §7.4 YEV-TYPE-18: a clause names the trait's arguments, and a trait takes as many as it declares. |
| `YEV3087` | `<name>` has no `where` clause granting `Iterable<T>`, so a `for` loop cannot walk it | Part 10 §10.3: a `for` over a type parameter walks it through the protocol, and the clause is what grants it. |
| `YEV3088` | `<name>` adds an item to a `List`, and `<type>` is not one | Part 07 §7.2: `push` answers a new list, so it takes one and a value of its element type. |
| `YEV3089` | `<name>` is declared twice as a parameter of one function | Part 08 §8.5: an anonymous function's parameters are its own, and one name binds one value. |
| `YEV3090` | `<name>` is declared more than once taking `<n>` argument`<s>`, and the set has no one answer | Part 08 §8.4: a name may hold more than one declaration when they take different numbers of arguments, and two that take the same number cannot be told apart. |
| `YEV3091` | `<name>` is declared more than once, so it is not a value: a value has one type, and the name alone does not say which declaration | Part 08 §8.4: a name is a value only when it holds one function. |
| `YEV3092` | the `else` of a `guard` has to leave the function, with `return`, `break` or `continue` | Part 10 §10.1: a guard whose `else` falls through would let the rest of the body run on a condition that did not hold. |
| `YEV3093` | cannot assign to `<name>` inside an anonymous function: it is captured as a copy, so the assignment would be lost | Part 08 §8.5: a capture is a copy taken where the anonymous function is written, so a write to it inside the body reaches nothing. |
| `YEV3094` | `<type>` has `<n>` values, and `<i>` is not a position: a position starts at 0 | An array whose length is known, read at a negative position written as a number. The checker refuses it as it refuses a position past the end (`YEV3049`), because the position is in the source. |
| `YEV3095` | a `File` is a resource, and a resource stays in the scope that opened it: `File` is written on a `let` or a `var`, not on a parameter, a return type, a field or an element of another type | Part 11 §11.5: a handle that left its scope before the move rule existed would be released while a name still held it. |
| `YEV3096` | a `File` is a resource, and a resource stays in the scope that opened it: it is not passed, returned, assigned to another name, stored in a container or a tuple, or captured by an anonymous function | Part 11 §11.5, the same rule from the value's side. An anonymous function copies every name it can see, so a resource in scope at the point one is written is refused too. |
| `YEV3101` | `<type>` is not something a borrow lends: every other value is a copy, and borrowing a copy changes nothing, so `&` is written before a resource | Part 11 §11.5: a borrow exists to lend a handle without moving it, and every other value is a copy. |
| `YEV3102` | a borrow lives for the call it is passed to, so `&File` is written on a parameter and nowhere else: not on a binding, a return type, a field or an element of another type | Part 11 §11.5: there is one lifetime here, the call, so a borrow that would outlive it is refused rather than given a longer life. |
| `YEV3103` | `<name>` is borrowed exclusively in this call, and an exclusive borrow promises that nothing else is reading it: take one `&mut` and no other borrow of it, or take shared borrows | Part 11 §11.5, YEV-MEM-03: several shared borrows are allowed, one exclusive borrow is allowed, and the two do not mix. |
| `YEV3105` | `?` needs a `Result`, and this is `<type>` | Part 12 §12.8: `?` unwraps a `Result` and nothing else. |
| `YEV3108` | `ensures` says what the value the function returns has to satisfy, and `<name>` returns nothing | Part 12 §12.8: a postcondition is about the returned value, and a function that returns `Unit` has none. |
| `YEV3107` | `?` returns the error it finds, so the function has to return a `Result`, and this one returns `<type>` | Part 12 §12.8: the error travels by returning it, so the function's own signature has to say it may fail. |
| `YEV3106` | `?` returns the error `<e>`, and this function returns `<type>`: the two have to be one type | Part 12 §12.8: the error travels as a value of the function's own error type. |
| `YEV3104` | expected a `File`, found `<type>` | Part 11 §11.5: `read_text` and `write_text` take a handle or a borrow of one, because neither takes the ownership. |
| `YEV3100` | `<name>` is declared outside the loop, and a move into the loop's body would release the handle when the turn ends: move it before the loop, or open it inside the body | Part 11 §11.5: a move is sound only when the scope it moves into outlives the one it moves from, and a loop body ends with every turn. |
| `YEV3099` | `<name>` was moved into `<other>`, and a handle has one owner: read `<other>`, or bind `<name>` again with `create` or `open` | Part 11 §11.5: binding a handle to a second name moves it (YEV-MEM-02), so the name it left is dead. |
| `YEV3098` | a call takes its arguments in order: named arguments are not implemented, so a name written here would be ignored | Part 08 §8.5: a name on an argument is a field name in a construction, and a call binds by position, so the name would change nothing and read as though it had. |
| `YEV3097` | `File` cannot be compared: a resource has no equality | Part 11 §11.5: a handle names an open file, and two handles are neither the same file nor a different one in any sense a program can use. |

## The intermediate representation (YEV5xxx)

These are the rules a YIR module is held to before any back end sees it (part
[16](docs/spec/16-compiler-and-ir.md) §16.2). They describe a compiler's own stage, so a program
never raises one: a violation is a defect in the lowering or in a module a test built by hand, and
the message names the function and block it is in.

| Code | Message | Why |
| --- | --- | --- |
| `YEV5001` | a block ends with exactly one terminator, and nothing follows it | A block that does not end, or ends twice, has no single successor. |
| `YEV5002` | a value is defined before it is used, and a function's parameters are all defined | SSA numbering: an operand names a value defined before it. |
| `YEV5003` | a value is defined once in order, and a jump goes to a block the function has | One definition per value, and a control transfer goes somewhere that exists. |
| `YEV5004` | a value an instruction takes has the type the instruction takes, and a branch tests a Bool | YIR is typed, so a type error is refused before a target is chosen. The condition in the row above is the rule. This code is what the validator raises for an instruction that has no code of its own for a bad operand; the instructions that do carry their own are checked under theirs (`YEV5010` for `build` and `field`, `YEV5017` for `case` and `case_field`, `YEV5006` for a call's arguments, `YEV5007` for a return and `YEV5009` for a phi), and the instructions named here are examples of the rule rather than a list that claims to be complete. An operation takes two values of one type, and `+` takes `Int64`, `Float64` or `String`, `- * /` take `Int64` or `Float64`, `%` takes `Int64`, `==` and `!=` take any one type, and `<` and `<=` take a number; `not` takes a `Bool`; `convert` takes `Int64` or `Float64` and converts to the other one; `is_some` and `unwrap` take an optional, and `none` names an optional type; `element` takes a tuple and a position that tuple has; `print` takes a number, a `Bool` or a `String` and nothing else; a tuple has at least one value; a `list` holds values of the element type it states, and `length`, `at` and `append` take a list, with `at` taking an `Int64` position and `append` an element of the list's element type; and a branch tests a `Bool`. Each of the shapes named here has its own refusal test in the validator's tests, beside the tests for the shapes the list instructions have. |
| `YEV5005` | a call or a spawn names a function the module declares and passes the number of arguments it takes | A call names one function and one arity, and so does a `spawn`, which starts one. |
| `YEV5006` | a call passes an argument of the type the parameter has | The argument types are part of the call. |
| `YEV5007` | a return has the type the function returns | A function's result type is one type. |
| `YEV5008` | two functions do not share a name | A call by name names one function. |
| `YEV5009` | a `phi` names one incoming value per block that enters it, defined in that block, and the phis come first | Part 16 §16.2: a value is defined once, so a block that runs more than once carries a value out through a `phi`, and a `phi` is the first instruction of its block. |
| `YEV5010` | a struct is built from the fields it declares, and a field is read from a struct that has it | Part 16 §16.2: YIR carries the structs a module declares, so a value of a struct type is built from its fields in order and a field is read by its position. |
| `YEV5017` | an enum is built from a case it declares, and a case is tested and read from an enum that has it | Part 16 §16.2: YIR carries the enums a module declares, so a value of an enum type is built from one of its cases, a case is tested by name, and a field is read from the case it names. |
| `YEV5030` | every instruction carries the source line it was written on, and a block has one line per instruction | Part 31 §31.2: a debug build maps an address back to a line, and a module whose lines and instructions do not line up cannot be mapped at all. |
| `YEV5018` | a field is read from the case the value is, and this run read another | Part 16 §16.2: a validator cannot know which case a value holds, so the run checks it and stops when a field is read from a case the value is not. |
| `YEV5019` | a run reaches a trap, which is a path the program says it does not take | Part 16 §16.2: a `match` whose arms all fail leaves no value to continue with, so the lowering carries that path as a `trap` and a run that arrives there stops rather than continuing with a value the program never chose. |
| `YEV5011` | a run names a function the module declares | Part 16 §16.2: the evaluator that runs YIR before a back end exists is asked for an entry the module does not declare. A module that is not a YIR module is refused by the validator, with the rule it breaks, before the evaluator sees it. |
| `YEV5012` | a run gives the entry the arguments its parameters take | Part 16 §16.2: the arguments of a run come from outside the module, so their number and types are checked at the entry rather than by the validator. |
| `YEV5013` | a run divides by zero or takes a remainder by zero, and neither is a value | Part 16 §16.2: a run that divides by zero, or takes a remainder by zero, stops and names the function it happened in. |
| `YEV5020` | a run computes an integer outside the range Int64 has | Part 16 §16.2: a lowered module's arithmetic is `Int64` arithmetic, so a result that does not fit stops the run here. The interpreter stops on the same programs with `YEV4078` and this same sentence. |
| `YEV5021` | a run converts a number the type it asks for cannot hold | Part 07 §7.6 and part 16 §16.2: a conversion between `Int64` and `Float64` is the only one YIR carries, and a float that truncates outside `Int64` stops the run rather than becoming a number nobody asked for. The interpreter stops on the same programs with `YEV4017`, and the sentence names the value, `Int64` and its range in both. |
| `YEV5022` | a run reads the value of a `none` | Part 16 §16.2: a value is read out of an optional only where the run has established it is there, which is what `??` does; a module that reads one out of a `none` is a module the lowering did not build, and the run says so instead of answering nothing. |
| `YEV5023` | a run reads a position a list does not have | Part 08 §8.4 and part 16 §16.2: a list is a handle to storage the module owns, and a position is checked against its length when the program runs. The interpreter stops on the same programs with `YEV4026` and the same sentence, `this list has N values, and this reads position I`. |
| `YEV5024` | a run copies a range a list does not have | Part 07 §7.2 and part 16 §16.2: the bounds of `subsequence` are checked when the program runs, because they may be computed. The interpreter stops on the same programs with `YEV4032` and the same sentence. |
| `YEV5028` | a construct the native back end does not compile yet | Part 31 §31.2 and part 16 §16.3: a native build must never answer differently from the interpreter, so a construct the back end cannot emit correctly is refused by name rather than emitted as something that runs and is wrong. The refusal names the construct and the function, and the list of constructs it can emit grows stage by stage. |
| `YEV5029` | this run reached the end of the memory this back end gives it | Part 16 §16.5: a compiled program allocates from a fixed arena this back end gives it, and a run that exhausts the arena stops there. The interpreter has no such limit, because it allocates from the host, so the ceiling is a stated property of this back end rather than of the language, the way the interpreter's statement ceiling in part 17 §17.4 is a property of the interpreter. |
| `YEV5034` | a run read a file larger than the bytes a run holds for one | Part 20 §20.5 and part 16 §16.5: a `read_bytes` call reads at most a mebibyte, and a file larger than that stops the run rather than answering a shortened file, because a shortened file is a wrong answer and not a small one. The number after the sentence is that mebibyte, and a file of exactly that many bytes is read: only a byte past it stops the run. The ceiling is this back end's, like the arena's, and the interpreter has none. |
| `YEV5040` | a run queued more tasks than it can hold waiting at once | Part 13 §13.4: the queue holds `TASKS` tasks and the check runs before the tail moves, so the largest identity a spawn takes is `TASKS` and the three arrays, each `TASKS + 1` entries, are in bounds at it. The message is written and the run stops with status 1. The sentence names both numbers: the room the run has and the identity the refused spawn would have taken - `it holds 4096, and this spawn is 4097` on the machine that runs the suite. Before this row was written the sentence ended at a colon and printed neither number. Watched by `a_run_that_queues_more_tasks_than_it_holds_is_refused_by_name`, which spawns past the room and holds the message; with the check removed the same program ends with status 0 and writes past the arrays in silence. |
| `YEV5035` | a run read a file whose bytes do not fit in the memory it has as a list of values | Part 20 §20.5 and part 16 §16.5: the answer is a list with one slot of eight bytes for each byte of the file, and the bytes themselves are in the arena too, so a file small enough to read can still be too large to answer, and the run stops naming the file's size rather than reporting the end of the arena from inside the allocator. Two ceilings, and a stop names the one it hit: a mebibyte of bytes (`YEV5034`), and nine bytes of arena for each byte of the file - the slot and the byte (`YEV5035`). Measured on the machine that runs the suite: 900 KiB answers 921600 bytes, 950 KiB and 1000 KiB stop with this code naming 972800 and 1024000, and 1040 KiB stops with `YEV5034`. Before this sentence was true the check counted only the slots, so the arena stopped the run at about half the size the check allowed and the stop was `YEV5029` from inside the allocator; then it counted the slots and the bytes but not the eight-byte length header of the list the read answers, so the hole was one size per path length - with the 14-byte path `/tmp/rb/s.bin`, 932,065 bytes stopped with `YEV5029` and 932,066 with this code. Both headers are counted now: with the same path, 932,065 bytes stop with this code. What is left is not this defect: a program that copies the answer, or holds other values, can still reach the arena at a size this check allows, because the check knows what the read costs and not what the program does next. |
| `YEV5032` | a run takes a range a text does not have | Part 09 §9.4: `text_slice` takes a range inside the text, and a range that starts before it, ends after it, or ends before it starts stops the run with the sentence the interpreter uses for the same condition, which stops with `YEV4050`. The number is this evaluator's own because it reports a module rather than a program. |
| `YEV5033` | a run cuts a text inside a character | Part 09 §9.4: a `String` is UTF-8, so a cut between the two bytes of one character stops the run rather than answering half a character, with the sentence the interpreter uses for the same condition, which stops with `YEV4051`. |
| `YEV5031` | a run reads a byte from outside a text | Part 09 §9.4: `text_byte` reads a byte the text has, and a position the text does not have stops the run with the sentence the interpreter uses for the same condition, which stops with `YEV4052`. The number is this evaluator's own because it reports a module rather than a program, the way `YEV5027` is. |
| `YEV5027` | a run reaches a `panic` or an `assert` that does not hold | Part 12 §12.8: the report is the language's, so the module builds the interpreter's sentence — what failed, what the program said, and every call in progress with the line its call is written on. The interpreter stops on the same programs with `YEV4043` for a panic and `YEV4044` for an assertion, and the sentence is the same. |
| `YEV5026` | a run computes a `Float64` outside the range the type holds | Part 07 §7.1 and part 16 §16.2: `Float64` holds the finite range, so an arithmetic result beyond it stops the run rather than answering an infinity. The interpreter stops on the same programs with `YEV4017` and the same sentence. |
| `YEV5025` | a run recurses past the call-depth limit | Part 08 §8.5 and part 16 §16.2: the call-depth limit is a property of the language, not of the layer that enforces it, so a module that recurses without a base case stops at the same depth and with the same sentence as the interpreter, which stops on the same programs with `YEV4005`. |
| `YEV5014` | a run executes at most the number of instructions a run may execute | Part 16 §16.2: a module that does not finish is stopped rather than running until the process is killed. |
| `YEV5015` | a run writes what the program printed, and the output could not be written | Part 16 §16.2: a run writes the program's output to the stream it was given, and a stream that refuses it stops the run with the function it happened in. |
| `YEV5016` | a construct the lowering does not reach yet is refused where it appears | Part 16 §16.1: the lowering from the checked tree to YIR reaches a subset of the language, and a construct outside it is refused at the place it appears rather than lowered into something that means less than the source says. |



## Assembly (YEV6xxx)

These are the refusals of the YEV Assembler, which reads YEV Machine Assembly (part
[31](docs/spec/31-independence-and-native-toolchain.md) §31.3). A program never raises one: the
text is what the back end writes or what a person writes by hand, and a refusal names the line it
is on, so the span points into the assembly file rather than into a YEV source.

| Code | Message | Why |
| --- | --- | --- |
| `YEV6001` | `<mnemonic>` is not an instruction of the x86-64 target this assembler builds for | YEV-IND-09: an instruction is tied to the architecture and ISA it is written for, so a mnemonic this target does not have is refused where it is written rather than encoded. |
| `YEV6002` | `<mnemonic>` takes no `<operands>` here | YEV-IND-09: a form is a mnemonic with the operand kinds it takes, and operands of another kind are refused at the line they are written on. |
| `YEV6003` | `<name>` is not a register of the x86-64 target | YEV-IND-09: register names are verified against the target's register file rather than passed to an encoder. |
| `YEV6004` | `<directive>` is not a directive this assembler knows | YEV-IND-10: the assembler supports the directives it documents, and one it does not know is refused rather than ignored, because an ignored directive is an object that is not what its text says. |
| `YEV6006` | the immediate `<value>` does not fit the `<width>` `<mnemonic>` takes here | Part 31 §31.3: the machine has no form that carries a wider value for that shape, so encoding it would truncate a number the program wrote. A value that does fit a wider form of the same mnemonic is accepted in that form, which is why `mov rax, 0x123456789` is a ten-byte move and `movq [rax], 0x123456789` is refused. |
| `YEV6005` | a line is a label, a directive or an instruction, and this one is none of the three | Part 31 §31.3: the text has three shapes, and a line outside them is a mistake in the text rather than something to guess at. |
| `YEV6007` | `<label>` is defined twice in this section, and a label names one place | Part 31 §31.3: a name is one place, so a second definition is refused rather than allowed to move the first. A numeric label is the exception the text states: `1:` may be written many times, and `1f` and `1b` are what name one of them. |
| `YEV6008` | `<directive>` writes bytes into `<section>`, and a section of no bytes holds none | Part 31 §31.6: `.bss` is a section the file does not carry, so a directive that writes bytes there would either write nothing or make the section a different one. `.space` is the directive that belongs there. |
| `YEV6009` | `<register>` is not a register an address is made of | Part 31 §31.3: an address is a 64-bit register, and the index field has no encoding for `rsp` at all — the number it would write is the one that means "no index". Refusing it is what keeps the encoder from writing a different address than the text says. |
| `YEV6010` | `<directive>` was given an argument it does not take: `<what it takes>` | Part 31 §31.3: each directive's arguments are a kind, and an argument of another kind is refused where it is written rather than written into the object as something else. |
| `YEV6011` | `<flags or type>` is not a section flag or type this assembler writes | Part 31 §31.6: the sections the target's loader reads are the ones this assembler writes, and a flag or a type it does not write is refused rather than approximated. |
| `YEV6012` | `.space <size>` is not a size | Part 31 §31.6: a section holds a number of bytes, and a number below zero is not one. |
| `YEV6013` | a frame is described where no frame is open, or opens where no name is written | Part 31 §31.2 and §31.7: the unwinding tables describe the frame of a function, so a `.cfi_startproc` has to name the code it describes and a frame directive outside a frame has nothing to describe. |
| `YEV6014` | the file is not an ELF64 relocatable object this linker reads: `<why>` | Part 31 §31.4: a linker begins by reading what it was given, and a file whose class, byte order, type, machine or section headers are not the target's is refused by name rather than read as though it were. |
| `YEV6015` | `<name>` is defined in `<file a>` and again in `<file b>` | Part 31 §31.4: a link that picked one of two definitions would run a different program than the one written, so the conflict is refused and both objects are named. |
| `YEV6016` | `<file>` refers to `<name>`, and no object given to the linker defines it | Part 31 §31.4: an undefined name is refused with the object that wants it, so the message says which input to fix rather than only which name is missing. |
| `YEV6017` | `<file>` needs `<type>` at `<offset>` in `<section>`, and this linker applies `R_X86_64_64`, `R_X86_64_PC32` and `R_X86_64_PLT32` only | Part 31 §31.4: a relocation this linker cannot apply is refused by name rather than left in the field, because a field holding a number the linker never computed is an object that looks linked and is not. The reader keeps the type as the object records it; the resolver is where the decision is made. |
| `YEV6018` | `<file>` carries `<section>`, and the startup this linker produces does not call a constructor array, so the section would be placed and never called | Part 31 §31.4: the startup this linker produces does not call constructors, so an object carrying `.init_array` or `.fini_array` is refused rather than linked into a program where nothing runs it. The host's own `ld` does not run them either, which is why the ground is the missing startup and not a difference from the host. |
| `YEV6019` | `<file>` defines `<name>` as a common block, and this linker does not decide where a common block lives | Part 31 §31.4: a common block is a name whose place the linker chooses, and this linker places nothing it was not told to place, so a common block is refused by name rather than given an address that no rule produced. |
| `YEV6020` | no object defines `_start`, which is the name a program's entry point has and the only place the kernel can be given | Part 31 §31.4: a program with no entry point would link with an entry of zero and the kernel would jump to address zero, which looks like a compiler bug rather than a link error. The undefined-name refusal cannot catch it, because nothing has to refer to `_start` for a program to be written. |
| `YEV6021` | `<file>` is not an object of the format version this linker reads: `<why>` | Part 31 §31.4: an object states its format version in a `.note.yev` note, and the linker reads that before anything else, so an object of another version is refused by its version rather than by a parse failure three steps in. The sentence says which of the ways it is not: it carries no note and so does not say which version it is, its note is not a version note, its note is owned by someone other than `YEV`, or its version word is not the one this linker writes. The file's own checks come first, so a file that is not an object at all is refused as that and not as a version problem, and the version is recorded on the object read, so a link refuses an object it cannot date. |
| `YEV6025` | `<file>` gives `<section>` the address `<address>`, and a relocatable object's sections are placed by the linker: the address is ignored | Part 31 §31.4: the linker chooses every address in the output, so an address an object carries is not honoured; the refusal says so rather than leaving a reader to wonder whether it was. |
| `YEV6026` | `<file>` asks for a layout that does not fit the address space: `<section>` is `<size>` bytes at alignment `<align>` | Part 31 §31.4: the layout cursor only moves forward and every move is checked, so a section that would take it past the last address is refused rather than wrapped. A wrapped cursor puts two sections at one address, and in a release build that is a linked program that is silently wrong. |

## Runtime (YEV4xxx)

| Code | Message | Notes |
| --- | --- | --- |
| `YEV4001` | `return` outside of a function | The check catches this; the interpreter refuses it as well. |
| `YEV4002` | could not write program output: `<error>` | Raised when the output cannot be written at the end of the run, so there is no source position. |
| `YEV4003` | could not write program output: `<error>` | Raised by `print`, with the position of the call. |
| `YEV4004` | unknown function `<name>` | |
| `YEV4005` | maximum call depth (200) reached in `<name>`; is a recursive call missing its base case? | The limit is a guarantee: the interpreter runs on a stack large enough to reach it. |
| `YEV4006` | undefined variable `<name>` | |
| `YEV4007` | undefined variable `<name>` | Raised on assignment to an undeclared name at run time. |
| `YEV4008` | `<what>` must be a bool, found `<type>` | A condition in `if` or `while`. |
| `YEV4009` | integer overflow in unary `-` | Integer arithmetic is checked; it never wraps silently. |
| `YEV4010` | cannot apply `<operator>` to `<type>` | |
| `YEV4011` | remainder by zero | |
| `YEV4012` | `%` works on integers only | |
| `YEV4013` | `<operator>` is handled by short-circuit evaluation | Guards a code path that must not be reached. |
| `YEV4014` | cannot apply `<operator>` to `<type>` and `<type>` | |
| `YEV4015` | integer overflow in `<operator>` | A `Int128` operation whose result does not fit 128 bits. `Int64` arithmetic stops with `YEV4078`, which is the condition a lowered module shares. |
| `YEV4016` | division by zero | |
| `YEV4017` | the value `<value>` is outside the range of `<type>`, which holds `<range>` | Part 07 §7.1: a fixed width is enforced while the program runs as well as when it is compiled, so an `Int8` that reaches 128 stops the program instead of wrapping. |
| `YEV4019` | `break` and `continue` leave a loop, and this is not inside one | The checker refuses it (`YEV3033`); the interpreter refuses it as well rather than trusting that the checker ran. |
| `YEV4020` | `<type>` has no field `<name>` | The checker refuses it (`YEV3046`); the interpreter refuses it as well. |
| `YEV4021` | no arm of this `match` matched the value | The checker proves that a `match` covers every case, so a checked program cannot reach this; the interpreter refuses rather than trusting it. |
| `YEV4022` | `<type>` is not something a `for` loop can walk: it walks a `List<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` and a `Range` | The checker refuses it (`YEV3035`); the interpreter refuses it as well. |
| `YEV4057` | `cancel` asks a `Task` to stop, and `<type>` is not one | Part 13 §13.4: the checker refuses it (`YEV3134`); the interpreter refuses it as well. |
| `YEV4055` | `break` or `continue` left an anonymous function, and a function is left by `return` | Part 08 §8.5: a loop is left by `break`, and an anonymous function's body is not the function that holds the loop. |
| `YEV4034` | cannot open `<path>`: `<reason>` | Part 11 §11.5: `open` or `create` failed, and whether the file is there is not known before the program runs. |
| `YEV4035` | cannot write to `<path>`: `<reason>` | Part 11 §11.5: a write, or the flush at release, failed. |
| `YEV4036` | `<path>` was opened for writing, and this reads it | Part 11 §11.5: `open` reads and `create` writes, and a handle does one of the two. |
| `YEV4037` | cannot read `<path>`: `<reason>` | Part 11 §11.5: the read failed after the file was opened. |
| `YEV4038` | this file has been released: the scope that opened it has ended | Part 11 §11.5: the checker keeps a resource inside its scope, so this is the interpreter refusing an unchecked program. |
| `YEV4039` | `<path>` was opened for reading, and this writes to it | Part 11 §11.5, the other half of `YEV4036`. |
| `YEV4040` | expected a `String`, found `<type>` | Part 11 §11.5: a path and the text to write are `String`s. |
| `YEV4041` | expected a `File`, found `<type>` | Part 11 §11.5: the first argument of `read_text` and `write_text` is a handle the program opened. |
| `YEV4047` | a precondition did not hold: the condition this function declares was not met | Part 12 §12.8: a `requires` clause was false when the function was called. |
| `YEV4048` | a postcondition did not hold: the condition this function declares was not met | Part 12 §12.8: an `ensures` clause was false when the function returned. |
| `YEV4050` | `text_slice` takes a range inside the text, which is `<n>` bytes long, and `<from>` to `<to>` is not one | Part 09 §9.4: a slice's two positions are inside the text and in order, which a computed position is checked for when the program runs. |
| `YEV4051` | `text_slice` cuts at `<from>` and `<to>`, and a cut inside a character is not a text | Part 09 §9.4: a `String` is UTF-8, so a cut between the two bytes of one character is refused rather than answered with half a character. |
| `YEV4052` | `text_byte` reads a byte inside the text, which is `<n>` bytes long, and position `<i>` is not inside it | Part 09 §9.4: a byte is read by a position inside the text, which is checked when the program runs. |
| `YEV4053` | `<callee>` takes a function that takes nothing, and `<type>` is not one | Part 13 §13.4: the checker refuses it (`YEV3131`); the interpreter refuses a function value that is not a declared function or a closure. |
| `YEV4054` | `join` waits for a `Task`, and `<type>` is not one | Part 13 §13.4: the checker refuses it (`YEV3132`); the interpreter refuses it as well. |
| `YEV4033` | `join` waits for a task that is not on the queue: a task cannot wait for itself | Part 13 §13.4: a task joins a task that is queued or finished, and the one case left is a task that joined itself. |
| `YEV4058` | `await` may be written in a task body and nowhere else: the program itself has no queue to wait for | Part 13 §13.4: the program's own statements are not a task, so there is nothing for them to wait in. |
| `YEV4059` | `await` waits for a `Task`, and `<type>` is not one | Part 13 §13.4: the checker refuses it (`YEV3135`); the interpreter refuses it as well. |
| `YEV4060` | no task on the queue can finish: `<task>` is waiting, and nothing is left to run, with `are` for more than one | Part 13 §13.4: every task left is waiting for another task or for a channel nobody will use, so the queue is drained with work it cannot do, and the run names the tree rather than ending as if the tasks had run. |
| `YEV4061` | `await` is a statement of the frame it is written in, and this one is written inside a bigger statement: a task suspends between the statements of a frame, and a block, a branch or a `match` arm has no position in it | Part 13 §13.5.1: the queue resumes a task at the next statement of a frame, so a call inside a block, an `if` arm, a `match` arm or any other statement has no state to resume. A loop written at the top level of a frame's body does have a position (§13.5.3), and a `defer` block has its own code, `YEV4063`. |
| `YEV4062` | `YEV4062` is retired | Part 13 §13.4.2 refused `await` in a function a task body called. Phase 9B makes that call suspend, so the case is legal and the code is retired rather than reused; the refusal that remains is `YEV3140`. |
| `YEV4066` | a task body reads `<name>`, which is a `File` the program opened, and a handle does not cross into a task: it stays in the scope that opened it | Part 13 §13.4.4: a resource belongs to the scope that opened it, and a task's scope ends with the task. |
| `YEV4067` | `<callee>` takes a `TaskGroup`, and `<type>` is not one | Part 13 §13.4.7: the checker refuses it (`YEV3138`); the interpreter refuses it as well. |
| `YEV4068` | a task body reads `<name>`, which is a `TaskGroup` the program made, and a group does not cross into a task: it stays in the scope that owns it | Part 13 §13.4.7: a task that held the program's group could cancel the members another scope owns. |
| `YEV4071` | `send` puts a value on a channel, and this one is closed: no task will receive it | Part 13 §13.5.7: a closed channel takes no more values, so a program that sends to one is a program whose value nobody reads. |
| `YEV4072` | `channel` takes a capacity of at least one, and this one is `<capacity>`: this build's channels are buffered, so an unbuffered one is not built | Part 13 §13.5.7: the interface §13.3 writes has a default capacity of zero, which is an unbuffered channel, and this build has none. |
| `YEV4073` | `send` works on a `Channel<T>`, and `<found>` is not one | Part 13 §13.5.7: the checker refuses a value that is not a channel, so this is a program that was not checked. |
| `YEV4074` | `<word>` is a statement of the frame it is written in, and this one is written inside a bigger statement: a task suspends between the statements of a frame, and a block, a branch or a `match` arm has no position in it | Part 13 §13.5.2: a `send`, a `receive` or a `sleep` comes back to the statement it is written on, so the statement has to be the frame's own; §13.5.6 and §13.5.7 say the same about the clock and the two channel waits. |
| `YEV4075` | `stream` reads from a `Channel<T>`, and `<found>` is not one | Part 13 §13.5.9: the checker refuses a value that is not a channel, so this is a program that was not checked. |
| `YEV4076` | `next` works on a `Stream<T>`, and `<found>` is not one | Part 13 §13.5.9: the checker refuses a value that is not a stream, so this is a program that was not checked. |
| `YEV4077` | `with_timeout` waits for a number of milliseconds that is not negative, and this one is `<duration>` | Part 13 §13.5.10: a negative duration is one that has already passed, and answering it as no wait at all would hide a program that meant something else, the same rule `sleep` has (§13.5.6). |
| `YEV4078` | a run computes an integer outside the range Int64 has | Part 07 §7.1: a whole number is `Int64`, so a sum, a difference, a product, a quotient or a remainder that does not fit it stops the run rather than continuing with a number the program never computed. The interpreter computes in 128 bits so the overflow is visible, and stops here. A lowered module stops on the same programs with `YEV5020` and this same sentence: the number differs because a code's range names the phase that raises it (§part 16 §16.2), and the sentence is one because the condition is one. |
| `YEV4070` | `sleep` waits for a number of milliseconds that is not negative, and this one is `<millis>` | Part 13 §13.5.6: a negative duration is one that has already passed, and answering it as no wait at all would hide a program that meant something else. |
| `YEV4069` | `<callee>` may suspend, and a call that may suspend is a statement of the frame it is written in: a task suspends between those statements, and a block, a branch or a `defer` has no position in the frame | Part 13 §13.5.2: the checker refuses a call written inside a bigger expression (`YEV3140`); the interpreter refuses a call it reaches inside a block or a `defer` of a function, which no frame holds. |
| `YEV4064` | `join` waits for a task that was cancelled, and a task that did not run to its end answers nothing | Part 13 §13.4.3 and §13.4.5: a task cancelled before it ran, and a running task stopped at its next statement, produced no value, so `join` refuses rather than answering one. |
| `YEV4063` | `<word>` is written in a `defer` block, which runs after the statements of a task body: a task suspends between those statements, not inside what it defers | Part 13 §13.4: a task's deferred blocks run when its body ends, and the queue holds a task's remaining statements rather than what it deferred. `await`, `sleep`, `send` and `receive` all get this code there. |
| `YEV4049` | a clause needs a `Bool`, found `<type>` | Part 12 §12.8: the checker refuses this, so the interpreter reports it only for an unchecked program. |
| `YEV4046` | `?` needs a `Result`, found `<type>` | Part 12 §12.8: the checker refuses this, so the interpreter reports it only for an unchecked program. |
| `YEV4045` | an assertion needs a `Bool`, found `<type>` | Part 12 §12.8: `assert` takes a condition and a message, and the checker refuses anything else; this is the interpreter refusing an unchecked program. |
| `YEV4043` | panic: `<message>`, then `(at \`<function>\`, line \`<n>\`)` for each call in progress, innermost first | Part 12 §12.8: a panic is the last path for a programming defect, and its report says what stopped the run and the calls that led there. |
| `YEV4044` | an assertion failed: `<message>` with the same calls named | Part 12 §12.8: `assert` is a panic with a condition in front of it. |
| `YEV4042` | this program ran `<n>` statements, the most this interpreter runs: a program that needs more is one this bootstrap cannot run yet | Part 17 §17.4: the bootstrap's ceiling on a run, so a run that does not end is reported instead of hanging. |
| `YEV4023` | `len` counts the values in a `List`, an `Array`, a `Map` or a `Set`, and `<type>` is not one | The checker refuses it (`YEV3040`); the interpreter refuses it as well. |
| `YEV4024` | expected a whole number, found `<type>` | A range's two bounds are whole numbers, and a position is one. |
| `YEV4026` | `<what>` has `<n>` values, and this reads position `<i>` | A computed position is checked when the program runs. |
| `YEV4028` | `<name>` needs `<wanted>`, and `<type>` is not one | The checker refuses the same call (`YEV3055`); the interpreter refuses it as well. |
| `YEV4029` | `<name>` is `<type>`, and only a function can be called | The checker refuses the same call (`YEV3056`); the interpreter refuses it as well. |
| `YEV4030` | this call is on `<type>`, and only a function can be called | The checker refuses the same call (`YEV3058`); the interpreter refuses it as well. |
| `YEV4031` | `subsequence` copies a range of a `List` or an `Array`, and `<type>` is not one | The checker refuses the same call (`YEV3072`); the interpreter refuses it as well. |
| `YEV4032` | `subsequence` copies a range inside 0 to `<n>`, and this call asked for `<from>` to `<to>` | The bounds are checked when the program runs, because they may be computed: a start below zero, an end before the start, or an end past the last value is refused rather than clamped. |
| `YEV4025` | this tuple has `<n>` values, and this reads position `<i>` | The checker refuses the same read (`YEV3049`); the interpreter refuses it as well. |
| `YEV4080` | `$<name>` is a macro parameter, and the macro it belongs to was not expanded | Part 14 §14.2: a parameter exists only in a template, so one that reaches the interpreter is a compiler fault and says so rather than running. |
| `YEV4081` | `<name>!` is a macro call, and the macro it names was not expanded | Part 14 §14.2: a call exists only in the source the expansion reads, so one that reaches the interpreter is a compiler fault and says so rather than running. |

One number in the check range is a hole in the sequence, and it stays a hole because
a code is never reused: `YEV3018` is retired, never having been assigned to anything.


## The linter (YEV7xxx)

The linter reports on a program the compiler accepts; nothing in this range refuses a program. What
the rules are and how a lint is silenced is `docs/lint.md`.

| Code | Message | Notes |
| --- | --- | --- |
| `YEV7001` | a name is bound and never read in its function | Reported where the binding is written. A name a function never reads is dead weight, and deleting it changes nothing the program does. |
| `YEV7002` | a statement after `return` in the same block can never run | Reported once per block, at the first statement that cannot run, because a reader fixes the block rather than every statement in it. |

## The code pairs

One condition, one code, with the pairs below as the stated exceptions. A row lists
every code that reports one message, because the test in
`compiler/tests/diagnostics_doc.rs` reads this table both ways: no code may carry two
messages, and no message may carry a set of codes that is not exactly one row here.

| Condition | Codes | Why more than one |
| --- | --- | --- |
| `undefined variable <name>` | `YEV3005`, `YEV4006`, `YEV4007` | `YEV3005` is the checker refusing a read before the program runs. The interpreter refuses it too, because it must not depend on the checker having run: `YEV4006` for a read and `YEV4007` for an assignment to a name that was never declared. The two run-time codes carry one message because from the program's point of view it is one condition, and stay apart because they point at different things. |
| the program's output could not be written | `YEV4002`, `YEV4003` | One code cannot carry two positions: `YEV4002` has no source position, because the failure happens when the output is flushed after the last statement, and `YEV4003` points at the `print` that failed. |
| a token where the grammar expected something else | `YEV2005`, `YEV2006` | `YEV2005` names what was expected; `YEV2006` is used where the expectation has no better description than the token itself. The message shape is the same, the span and the hint are not. |
| a range a text does not have | `YEV4050`, `YEV5032` | The interpreter refuses it with `YEV4050` and the module evaluator with `YEV5032`, carrying the interpreter's sentence word for word, because a stop on either path must read the same. |
| a cut inside a character | `YEV4051`, `YEV5033` | The interpreter refuses it with `YEV4051` and the module evaluator with `YEV5033`, with the same sentence, for the same reason. |
| a byte read from outside a text | `YEV4052`, `YEV5031` | The interpreter refuses it with `YEV4052` and the module evaluator refuses it with `YEV5031`, carrying the interpreter's sentence word for word, because a stop on either path must read the same. The evaluator's numbers are its own throughout, the way `YEV5027` is, because it reports a module rather than a program. |
| a call to a function that does not exist | `YEV3009`, `YEV4004` | The checker refuses the call; the interpreter refuses it as well rather than trusting that the checker ran. |
| `break` and `continue` outside a loop | `YEV3033`, `YEV4019` | The resolver refuses it before the program runs; the interpreter refuses it too. |
| an integer outside the range `Int64` | `YEV4078`, `YEV5020` | The interpreter computes in 128 bits so that the overflow is visible, and a lowered module computes in `Int64`; both stop on the same programs with this one sentence. The pair is deliberate and is not merged: a code's range names the phase that raises it, so one number here would put one layer's number on another layer's phase, and the shared sentence is what makes the two paths answer the same thing. |
| a number that leaves the range its type holds | `YEV4017`, `YEV5026` | A `Float64` beyond its finite range is refused by both layers with one sentence; the interpreter's number is the one it uses for every width, and the module's is the one for the run. |
| a call that recurses without a base case | `YEV4005`, `YEV5025` | The depth the language documents is enforced in both layers, with one sentence and each layer's own number. |
| a range a list does not have | `YEV4032`, `YEV5024` | `subsequence` checks its bounds when the program runs, in both layers, with one sentence and each layer's own number. |
| a position a list does not have | `YEV4026`, `YEV5023` | The interpreter reads a list's storage directly and a module reads it through the handle, so the two raise their own phase's number; the sentence is one because the condition is one. |
| a `for` loop over a value it cannot walk | `YEV3035`, `YEV4022` | The checker refuses it; the interpreter refuses it too. |
| `len` of a value that is not a list | `YEV3040`, `YEV4023` | The checker refuses it; the interpreter refuses it too. |
| a field that the value does not have | `YEV3046`, `YEV4020` | The checker refuses it; the interpreter refuses it too. |
| a value that cannot be read by position | `YEV3053`, `YEV4027` | The checker refuses it; the interpreter refuses it too. |
| a container builtin given the wrong container | `YEV3055`, `YEV4028` | The checker refuses it; the interpreter refuses it too. |

Two codes are two spellings of one condition without sharing a message, so they are
not rows above: `YEV3006` (a call to a known function with the wrong number of
arguments) and `YEV3007` (the same condition when the callee is not a known function,
which cannot name the function's arity). They are kept apart because the second has
nothing to say about the arity it expected.

## Adding a diagnostic

1. Pick the next free number in the phase's range. Do not renumber anything.
2. Write the message as one lowercase line that names what was expected and what
   was found, and points at the smallest span that explains it.
3. Add the row to this file in the same commit.
4. Add a conformance case that provokes it, in `tests/conformance/cases/`, with
   its `.err` expectation. A diagnostic with no case is a message nobody has seen
   work.
