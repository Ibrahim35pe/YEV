# 06 — Lexical structure, keywords and literals

**Status:** normative. **Merged from:** Draft §6, §6.1–§6.3.

## 6.1 Properties of the source text

**YEV-LEX-01.** The standard encoding of source files MUST be UTF-8.
**YEV-LEX-02.** Keywords and names MUST be case-sensitive.
**YEV-LEX-03.** Names MAY contain Unicode letters under a defined normalization
policy, with a warning about characters that are visually confusable. The
normalization form and the confusable rule are a specification decision; see
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), Q-05.

Until that decision is made, the compiler implements the conservative reading: it
normalizes nothing and reports nothing, so a name is exactly the characters the
program wrote. The reading is recorded here rather than left implicit, and changing
it later is a visible, tested change (Q-05 stays open).
**YEV-LEX-04.** Whitespace and line breaks organise reading and MUST NOT change
meaning except inside literal text.
**YEV-LEX-05.** Comments MUST be available in a single-line form `//` and a
multi-line form `/* ... */`, with documentation comments `///` and `/** ... */`.
**YEV-LEX-06.** Literal text MUST support double quotation, multi-line text, the
standard escapes, and controlled interpolation.
**YEV-LEX-07.** Numeric literals MUST support decimal, binary, octal and
hexadecimal, digit separators, and suffixes that fix the type.

The two spellings the documents require but do not fix are YEV's own decisions,
recorded here and pinned by conformance cases:

- **Multi-line text** opens and closes with `"""`. Everything between the
  delimiters is the value, line breaks included, with the same escapes as a
  one-line literal. There is no indentation stripping: a language that silently
  removes leading spaces makes a value depend on how the source is laid out.
- **A literal fixes its type with `#` and the type's name**: `255#UInt8`,
  `1.5#Float32`, `0b1010#UInt8`. The type belongs to the value rather than to the
  name it is bound to, and `#` cannot be mistaken for an annotation or a map key.
  A suffix MUST name a numeric type from part [07](07-types-and-values.md) §7.1.
  `Byte`, `Bytes` and `Buffer` are not numeric types there: they are raw data, so
  a number cannot take their type by a suffix (`YEV1016`).
  The value MUST fit the type it names (`YEV1015`). For a whole number the check is
  on the magnitude, because the sign is a separate token and a suffix cannot see
  it: `-128#Int8` is the lowest `Int8` and has to be writable, and whether the
  signed value is in range is the type checker's question (Phase 2). For a number
  with a fractional part the check is on the absolute value against the type's
  range: `70000.0#Float16` is rejected because binary16 holds up to 65504, and
  `1e39#Float32` because binary32 holds about 3.4e38.
  A decimal literal MAY also carry an exponent: `1e3`, `1E3`, `1.5e2`, `2e-2`. The
  exponent is written `e` or `E`, may be signed, and needs at least one digit
  (`YEV1023`). A number written with an exponent is a number with a fractional part
  as far as its type is concerned, so it takes a float type and not an integer one.
  An integer literal is held in 128 bits, so that the lowest 64-bit value can be
  written with a minus sign in front of it: `-9223372036854775808` is a literal, and
  `-9223372036854775808#Int64` is that literal with its type fixed.

  The two limits, stated once and completely, because they are the compiler's and not
  the language's:

  - **A value a program can hold is a 64-bit signed integer**, so a literal whose value
    falls outside −9223372036854775808 to 9223372036854775807 is refused with
    `YEV3014` even when the type its suffix names would hold it. That makes the
    following bounds unwritable today: everything above 9223372036854775807, which
    includes `UInt64`'s highest value (18446744073709551615) and `UInt128`'s values
    above 9223372036854775807, and everything below −9223372036854775808, which
    includes `Int128`'s values below that point. The cases `integer_too_large`,
    `wide_integer_suffix` and `int128_below_int64` pin the three sides of this.
  - **A literal's digits are held in a signed 128-bit integer**, so a magnitude beyond
    170141183460469231731687303715884105727 is refused by the lexer with `YEV1021`.
    That is `Int128`'s lowest value (its magnitude is one more than that) and
    `UInt128`'s highest value. The cases `int128_minimum` and `uint128_maximum` pin
    them.

  Both limits lift with the 128-bit types in Phase 2. Until then a bound that is
  refused is refused, and this paragraph names every one of them.

## 6.2 The reserved words

The list below is the reserved vocabulary the specification proposes. It is
grouped the way the source document groups it.

| Group | Reserved words |
| --- | --- |
| Definitions and modules | `module`, `package`, `import`, `export`, `pub`, `internal`, `protected`, `private`, `as`, `from` |
| Types | `type`, `struct`, `class`, `interface`, `trait`, `enum`, `record`, `union`, `alias`, `where`, `extends`, `implements` |
| Functions | `fn`, `init`, `operator`, `async`, `await`, `throws`, `try`, `catch`, `finally`, `throw`, `return`, `yield` |
| Values | `let`, `var`, `const`, `static`, `lazy`, `final`, `override`, `abstract`, `sealed`, `readonly` |
| Control | `if`, `else`, `match`, `when`, `for`, `in`, `while`, `loop`, `break`, `continue`, `guard`, `defer` |
| Concurrency | `actor`, `task`, `spawn`, `channel`, `select`, `isolate`, `unsafe` |
| Applications | `application`, `screen`, `component`, `state`, `computed`, `binding`, `theme`, `resource`, `permission` |
| Safety and platforms | `platform`, `capability`, `foreign`, `extern`, `target`, `feature` |

Plus the two boolean literals, `true` and `false`, which are reserved and are not
identifiers.

**The language of the keywords is English, and that is decided.** The author
settled it on 25 December 2026 (Q-12 in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md)):
the keywords are English words, and identifiers may be written in any language,
including Arabic. A program is therefore free to name things in Arabic while the
words the language itself uses stay one fixed vocabulary.

**YEV-LEX-08.** The final list MUST be fixed before release 1.0.
**YEV-LEX-09.** A new reserved word MUST NOT be introduced in a way that breaks a
valid program without a release policy or an explicit prior reservation.

## 6.3 Values and constants

The language supports text, numeric and boolean constants, composite values,
arrays, maps, sets, ranges and custom types.

```yev
const MAX_RETRIES: Int = 4
let displayName = "YEV"
var retryCount: Int = 0
let ratio: Float64 = 0.75
```

**YEV-LEX-10.** `const` SHOULD be used for values computed at compile time.

The bootstrap compiler implements `const` as a name bound to one literal: the
initializer MUST be a literal (`YEV3013`), the name MUST NOT be assigned to
(`YEV3012`), and the value is the literal the program wrote. That is the part of the
rule the compiler can honour before it has a constant-expression evaluator; a `const`
whose value is computed arrives with the type system in Phase 2, and the diagnostic
says so rather than quietly treating the initializer as run-time work.
**YEV-LEX-11.** `let` declares a value that cannot be reassigned. `var` declares a
value that can be changed.

The bootstrap compiler enforces this: assigning to a name declared with `let` is
refused with `YEV3010`, assigning to a `var` is allowed, and a parameter, which is
bound once by the call, is refused with `YEV3011`. Q-01 in
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) is closed, and the conformance cases
`let_reassignment`, `var_reassignment` and `parameter_is_bound_once` pin the three
behaviours.

## 6.4 The implemented subset, and the distance to this part

The bootstrap compiler implements a strict subset of this part. The table records
the subset exactly, because a specification that does not say what exists invites
false claims about what works.

| Element | Implemented today | This part requires |
| --- | --- | --- |
| Encoding | UTF-8 | UTF-8 |
| Case sensitivity | Keywords and names are case-sensitive | The same |
| Identifiers | A letter or `_`, then letters, digits or `_`; letters are Unicode letters | The same, plus a normalization and confusable policy |
| Comments | `//`, `/* */`, and `///` / `/** */` accepted as comments | The same, with documentation comments attached to declarations by tooling |
| Keywords | `let`, `var`, `const`, `fn`, `return`, `if`, `else`, `while`, `true`, `false`; every other §6.2 word is reserved and rejected as a name (`YEV1010`) | The full table in §6.2 |
| Integer literals | Decimal, `0b`, `0o`, `0x`, `_` between digits, `#Type` suffixes checked against the type's range, must fit a signed 64-bit integer | The same, and the suffix selects a runtime type in Phase 2 |
| Float literals | Digits, `.`, digits, an optional exponent, `_` between digits, `#Type` suffixes checked against the type's range, must be finite | The same, and the suffix selects a runtime type in Phase 2 |
| String literals | Double-quoted, `"""` multi-line, escapes `\n \t \r \0 \\ \"` | The same, plus controlled interpolation |
| Literal suffixes | `#Type` on a whole number or a number with a fractional part, checked for the type's range; an integer literal is held in 128 bits so the lowest 64-bit value can be written, and a value outside the 64-bit range is refused (`YEV3014`), as is a magnitude beyond 128 bits (`YEV1021`) | The same, with 128-bit literals and a suffix that selects the run-time type |
| `const` | A name bound to a literal, which cannot be assigned to (`YEV3012`, `YEV3013`) | A value computed when the program is compiled |
| Reassignment | `let` is immutable (`YEV3010`), `var` is mutable, a parameter is bound once (`YEV3011`) | The same |

Every gap in the last column is a compiler task. Each one is closed by a phase in
[../ROADMAP.md](../../ROADMAP.md) and pinned by a test in the conformance suite that
phase introduces; no gap may be closed by editing this table.
