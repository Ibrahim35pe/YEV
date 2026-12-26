# 14 — Metaprogramming, macros, reflection and generation

**Status:** normative. **Merged from:** Draft §14, §14.1–§14.4; Mobile §4.2 (meta
programming), §4.5 (reflection, serialisation, Unicode, localisation).

## 14.1 Attributes and annotations

YEV supports annotations and attributes on modules, functions, types, fields and
parameters. They are used for verification, code generation, service binding and
resource description.

**YEV-META-01.** Standard attributes MUST have a defined meaning and MUST be
verified at compile time wherever that is possible.

An attribute is written `@name` or `@name("text")` on the line before the function or the type it
applies to. The registry of names is closed: a name the language does not have is refused where it
is written (`YEV3150`), because an attribute nobody reads is a comment that looks like a rule.
Placement is one rule, enforced one way: an attribute is written before a declaration that reads
it, and one written anywhere else is refused with `YEV2048` rather than read and dropped. That is
the same code whether the attribute stands before a top-level statement, before a field, before a
declaration the registry has no meaning for, or before the closing brace of a block.

YEV writes no warnings — a diagnostic either refuses the program or is not written — so an
attribute whose meaning would be a warning in another language is a rule here. The one this
subset implements is `@deprecated("use load_v2")`: the name of that function may not be used,
wherever it appears (`YEV3152`), and the diagnostic is the message the attribute carries, so a
program that calls it learns what to call instead. A use is a call, a binding that takes the name
(`let f = load;`), the name passed as an argument (`call(load)`), the name returned, a field
initialised with it: each is refused at the name's own position, so a program cannot pass the name
on and call it under another name. A use is a use of the declaration the name resolves to, so a
local or a parameter that shadows the deprecated function is a different name and is not refused.
The attribute is written once on a declaration, and a second
one on the same declaration is refused (`YEV3153`), because a refusal carries one message and two
would leave the compiler to choose. A deprecated function whose name is never used is not refused
for existing, and the name inside the deprecated function itself is not a use, so a function that
calls itself still compiles.

## 14.2 Macros

**YEV-META-02.** The language MUST support macros that expand at compile time, with limits on time
and memory, and an isolated name context: a template binds no name, so it cannot capture or be
captured by the names an argument carries, and a free name in a template is resolved where the call
is written. The stronger form, a template that resolves its free names where it is declared, is not
built and is recorded in the roadmap's table of what is left.
**YEV-META-03.** A macro MUST NOT reach the network or the machine's files freely
during the build without a declared permission inside a build plugin.

The macros this subset implements are rewrites and nothing else, which is what makes that rule
hold by construction: `macro name($a, $b) { <expression> }` declares a template, and `name!(x, y)`
is replaced by the template with the argument trees in place of `$a` and `$b`. Nothing in a macro
runs while the program is built, so the build cannot read a file or open a socket through one. A
template forwards its parameters as far as it likes: `add!($v, 1)` inside a template puts the
caller's argument where `$v` was, at every depth, so one macro can be written in terms of another.

What isolation means here, exactly. A template binds no name, so it cannot capture an argument's
names, and an argument is inserted as the tree it is, never as text, so a name in an argument keeps
the meaning it had where the call was written. A free name in a template, though, is resolved where
the call is written: `macro plusG($v) { $v + g }` reads the `g` that is in scope at the call site,
so a caller's local is visible to the template. That is the boundary of this subset: the stronger
form, a template that resolves its free names where it is declared, needs a compile-time name
context of its own, and it is recorded in the roadmap's table of what is left rather than claimed
here.

A template may not carry `open`, `create`, `send`, `receive`, `sleep` or `with_timeout`
(`YEV3163`): a rewrite that carried a handle, a wait or the clock would hide that effect at every
call site, and the source a person reads would no longer say what the program does. A macro is
declared once (`YEV3165`), a call names a macro the program declares (`YEV3160`), and a call passes
one argument per parameter (`YEV3161`). The expansion is bounded twice: a macro that reaches itself
is stopped at 32 levels (`YEV3162`), and a program is stopped at 4096 expansions (`YEV3164`), so no
source text makes the build run for ever. `macro` is a keyword, and part
[06](06-lexical-structure.md) §6.2 records why the word was added to the reserved list.

## 14.3 Reflection

Reflection exposes metadata about the types, fields and functions that are
requested, and it MAY be reduced or disabled in a release build.

**YEV-META-04.** Reflection MUST NOT break performance optimisation, and it MUST
NOT force every application to embed all metadata.

The command takes a file, and a file that imports another module is refused with `YEV3125`, which
is what `yev derive` says about the same file: a program is built as a project with `yev run <dir>`,
and the two printers follow that rule rather than a rule of their own.

The implemented form of that rule is an attribute on a type: a `struct` written `@reflect` has its
description emitted, and a type that does not write it is not described at all, so a program that
asks for nothing emits nothing. `yev metadata <file>` prints exactly that description and nothing
else: the type's name and its fields with their types, in the order they are declared, with no
timestamp and no path, so two builds emit the same bytes. The command compiles the file first, so
it prints a description of a program that runs. An `enum` is not described yet, because an
attribute is not read on an enum in this subset.

## 14.4 Generation

YEV supports `derive` and code generation for compatibility interfaces,
serialisation, comparison and documentation.

**YEV-META-05.** Generated results MUST be inspectable, cacheable and
reproducible.

The one derivation this subset implements is `@derive(Eq)` on a `struct`. It generates `equal`, a
method of the type it is written on: `a.equal(b)` answers whether the two values agree on every
field, compared in the order the fields are declared. The generated declaration is an ordinary
extension of the type, so what runs is what a person reads, and `yev derive <file>` prints exactly
that source and nothing else. The command compiles the file before it prints, so the source it
prints is source the same file runs: a field that has no equality is refused with `YEV3057` there
too, rather than printed as a comparison that can never run. The text depends on the declaration
alone, so two builds of the same file print the same bytes and a build can be cached by them.
The command takes a file, and a file that imports another module is refused with `YEV3125`, which
is what `yev run` says about the same file: a program is built as a project with `yev run <dir>`,
and the printer follows the same rule rather than a rule of its own.

A field that has no equality is refused where the field is declared, because the generated
comparison would compare it (`YEV3057`). A comparison the subset does not generate is refused where
`@derive` is written (`YEV3154`), and a second `@derive(Eq)` on the same type is refused by the one
rule for a duplicate attribute (`YEV3153`). Not built: a derivation for an `enum`,
for serialisation or for documentation, which the phase that gives each of them a meaning adds to
the registry.

## 14.5 The mobile requirements

The mobile extension document adds requirements that bind the mobile pipeline and
are good rules for every target.

**YEV-META-06.** Macro units MUST have defined inputs and outputs, MUST be
inspectable, MUST be limited in resources and time, and MUST NOT make a network
connection or read the user's secrets during compilation.
**YEV-META-07.** Compile-time constants MUST be usable to fix platform and version
configuration.
**YEV-META-08.** Constraints MUST prevent unbounded generation and the
introduction of hidden dependencies.
**YEV-META-09.** The static analyser MUST examine the source, the mobile IR and the
dependencies for expected defects: using an interface that requires a permission
without checking it, updating the interface from a context that is not allowed,
leaking a resource, ignoring an error result, an unencrypted network connection,
or using an API that is not available on the targeted system version.

**Reflection, serialisation and text.**

- Reflection MUST be limited and safe, exposing only the type and field
  descriptions that are allowed, and it MUST be possible to disable or reduce it
  in a production build.
- Serialisation MUST use explicitly emitted schemas, data versions, size and depth
  limits, and safe handling of untrusted data.
- Text handling MUST be unified for normalization, comparison and text direction,
  with support for right-to-left scripts, mixed Arabic text, text shaping and
  emoji.
- Localisation MUST manage translations, plurals, gender and multiple forms, and
  time, number and currency formatting by region.

**YEV-META-10.** Deserialising untrusted data MUST enforce a size limit, a depth
limit and a schema. It MUST reject data that does not match the schema rather than
silently dropping fields.

## 14.6 The implemented subset

The bootstrap compiler builds this part in four increments, in this order, because each one is
what the next hangs off:

1. Attributes: `@name` and `@name(...)`, written on the line before a function or a type, with a
   closed registry whose meaning is a rule the checker enforces (YEV-META-01). Built: the
   registry, the refusal of a name it does not have (`YEV3150`), `@deprecated` with its message
   (`YEV3151`, `YEV3152`, `YEV3153`), and the placement rule (`YEV2048`) enforced at every place
   an attribute can stand without a declaration that reads it. Not built: an attribute on a
   field, and every other standard attribute, which the phase that gives one a meaning adds to
   the registry.
2. `derive`: `@derive(Eq)` on a type generates the comparison, and the generated source is written
   where a person and a test can read it, so two builds can be compared byte for byte
   (YEV-META-05). Built: `@derive(Eq)` on a `struct`, generating `equal` as an extension of the
   type over every field in declaration order, printed by `yev derive <file>`, with `YEV3154` for
   a comparison the subset does not generate, `YEV3153` for any attribute written twice on one
   declaration and `YEV3057` at a field that has no equality. Not built: a derivation for an
   `enum`, and the derivations for serialisation and documentation.
3. Reflection: metadata emitted only for what asks for it, so a build that asks for nothing
   carries nothing (YEV-META-04). Built: `@reflect` on a `struct`, whose description
   `yev metadata <file>` prints and a program that writes it nowhere does not emit at all, with
   `YEV3157` for an attribute on the kind of declaration it does not belong to and `YEV3158` for
   `@reflect` written with an argument. Not built: an `enum`'s description, and the measurement of
   an artefact, which waits for the native back end of Phase 11.
4. Macros: hygienic expansion with limits on time and memory, and no file or network access
   without a declared permission (YEV-META-02, YEV-META-03, YEV-META-06), proven by a test that
   tries to read a file from a macro and is refused. Built: `macro name($a) { <expression> }` and
   `name!(x)`, expanded before the program is checked, with `YEV3160` to `YEV3165` for a call that
   names no macro, a wrong number of arguments, a macro that reaches itself, a body that carries a
   handle, a wait or the clock, too many expansions and a name declared twice; the depth and the
   number of expansions are the limits on the work a macro can ask for. A macro's input is its
   parameters and its output is its template, both written in the source, which is where a person
   reads them. Not built: a printed expansion, which would be the macro's source made visible the
   way `yev derive` prints a derived method.

YEV writes no warnings: a diagnostic either refuses the program or is not written. So an
attribute whose meaning would be a warning in another language is a rule here, and §14.1's
"verified at compile time wherever that is possible" is the whole of what this subset does with
them.

The third acceptance item of Phase 10 — that reflection disabled in a release build produces a
smaller artefact — cannot be measured in this build. There is no artefact until the native back
end of Phase 11 produces one, and a program here is an interpreted tree. What this phase can
measure is the metadata it emits, with the attribute and without it, and the artefact measurement
is recorded for Phase 11 rather than claimed here.
