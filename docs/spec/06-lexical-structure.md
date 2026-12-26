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
  The value MUST fit the type it names (`YEV3015`). The check happens in the
  checker, not in the lexer, because the sign of a literal is a separate token:
  `-128#Int8` is the lowest `Int8` and fits, while `128#Int8` does not, and only the
  checker knows which of the two it is looking at.

  For a number with a fractional part the check is on the absolute value against
  the type's range: `70000.0#Float16` is refused because binary16 holds up to 65504,
  and `1e39#Float32` because binary32 holds up to 3.4028234663852886e38, which is the
  bound the message states. A negated literal is checked against the same bound with
  its sign kept, so the message prints the value the program wrote:
  `-65505.0#Float16` reports `-65505`. The cases that pin each end of each type are
  named once, in the table at the end of this section.
  A decimal literal MAY also carry an exponent: `1e3`, `1E3`, `1.5e2`, `2e-2`. The
  exponent is written `e` or `E`, may be signed, and needs at least one digit
  (`YEV1023`). A number written with an exponent is a number with a fractional part
  as far as its type is concerned, so it takes a float type and not an integer one.
  An integer literal is held in 128 bits, so that the lowest 64-bit value can be
  written with a minus sign in front of it: `-9223372036854775808` is a literal, and
  `-9223372036854775808#Int64` is that literal with its type fixed.

  The limits, because they are the compiler's and not the language's:

  - **The compiler's integers are signed 128-bit**, so a literal's digits have to fit a
    signed 128-bit integer: a magnitude beyond 170141183460469231731687303715884105727
    is refused by the lexer with `YEV1021`.
  - **A literal's value has to fit the type it takes**: the type its suffix names, or
    `Int64` when the program names no type and the context gives none. A value outside
    that range is refused by the checker with `YEV3015`, which is the same rule that
    refuses `128#Int8`.

  Between them the two rules refuse two bounds of the types in part
  [07](07-types-and-values.md) §7.1:

  | Bound | Value | Refused with |
  | --- | --- | --- |
  | `Int128`'s lowest | −170141183460469231731687303715884105728 | `YEV1021` |
  | `UInt128`'s highest | 340282366920938463463374607431768211455 | `YEV1021` |

  The cases that pin the ends of the types in part [07](07-types-and-values.md) §7.1
  are in this table, and nowhere else in this part. A cell names the case that holds
  a value at that end, and the cases that refuse a value past it.

  | Type | Lowest value | Highest value |
  | --- | --- | --- |
  | `Int8` | `negative_bounds` accepts `-128#Int8`; `int8_lower_bound` refuses `-129#Int8` with `YEV3015` | `literal_suffixes` accepts `127#Int8`; `int8_upper_bound` refuses `128#Int8` with `YEV3015` |
  | `Int16` | `negative_bounds` accepts `-32768#Int16`; `int16_lower_bound` refuses `-32769#Int16` with `YEV3015` | `literal_suffixes` accepts `32767#Int16`; `int16_upper_bound` refuses `32768#Int16` with `YEV3015` |
  | `Int32` | `negative_bounds` accepts `-2147483648#Int32`; `int32_lower_bound` refuses `-2147483649#Int32` with `YEV3015` | `literal_suffixes` accepts `2147483647#Int32`; `int32_upper_bound` refuses `2147483648#Int32` with `YEV3015` |
  | `Int64` | `int64_minimum` accepts `-9223372036854775808#Int64`; `int64_below_minimum` refuses `-9223372036854775809#Int64` with `YEV3015` | `integer_bounds` accepts `9223372036854775807`; `integer_too_large` refuses `9223372036854775808` with `YEV3015` |
  | `Int128` | `int128_minimum` refuses `-170141183460469231731687303715884105728#Int128` with `YEV1021` | `int128_maximum` accepts `170141183460469231731687303715884105727#Int128`; `int128_below_int64` accepts `-170141183460469231731687303715884105727#Int128` |
  | `UInt8` | `uint8_lower_bound` refuses `-1#UInt8` with `YEV3015` | `literal_suffixes` accepts `0xFF#UInt8`; `uint8_upper_bound` refuses `256#UInt8` with `YEV3015`; `based_literal_suffix_does_not_fit` refuses `0x100#UInt8` with `YEV3015` |
  | `UInt16` | `uint16_lower_bound` refuses `-1#UInt16` with `YEV3015` | `literal_suffixes` accepts `65535#UInt16`; `uint16_upper_bound` refuses `65536#UInt16` with `YEV3015` |
  | `UInt32` | `uint32_lower_bound` refuses `-1#UInt32` with `YEV3015` | `literal_suffixes` accepts `4294967295#UInt32`; `uint32_upper_bound` refuses `4294967296#UInt32` with `YEV3015` |
  | `UInt64` | `uint64_lower_bound` refuses `-1#UInt64` with `YEV3015` | `wide_integer_suffix` accepts `18446744073709551615#UInt64` |
  | `UInt128` | `uint128_lower_bound` refuses `-1#UInt128` with `YEV3015` | `uint128_maximum` refuses `340282366920938463463374607431768211455#UInt128` with `YEV1021`; `uint128_above_int64` accepts `9223372036854775808#UInt128` |
  | `Float16` | `negative_bounds` accepts `-65504.0#Float16`; `float16_negative_upper_bound` refuses `-65505.0#Float16` with `YEV3015` | `literal_suffixes` accepts `65504.0#Float16`; `float16_upper_bound` refuses `65505.0#Float16` with `YEV3015`; `float_suffix_does_not_fit` refuses `70000.0#Float16` with `YEV3015` |
  | `Float32` | `negative_bounds` accepts `-3.4e38#Float32`; `float32_negative_upper_bound` refuses `-3.5e38#Float32` with `YEV3015` | `literal_suffixes` accepts `70000.0#Float32`; `float32_upper_bound` refuses `3.4028235e38#Float32` with `YEV3015` |
  | `Float64` | no case at either end: a literal past `f64::MAX` is refused as `YEV1003` before a suffix is read, which `float_too_large` shows | no case, for the same reason |
  | `Decimal` | no case: `Decimal` is refused as a type until its exact arithmetic exists (`YEV3026`) | no case, for the same reason |

  The compiler's integers are 128 bits wide from Phase 2 on. The lowest `Int128` and
  the upper half of `UInt128` need an unsigned 128-bit value to hold, which arrives
  with the back end; until then they are the two bounds above.

## 6.2 The reserved words

The list below is the reserved vocabulary the specification proposes. It is
grouped the way the source document groups it.

| Group | Reserved words |
| --- | --- |
| Definitions and modules | `module`, `package`, `import`, `export`, `pub`, `internal`, `protected`, `private`, `as`, `from`, `macro` |
| Types | `type`, `struct`, `class`, `interface`, `trait`, `extension`, `enum`, `record`, `union`, `alias`, `where`, `extends`, `implements` |
| Functions | `fn`, `init`, `operator`, `async`, `throws`, `try`, `catch`, `finally`, `throw`, `return`, `yield` |
| Values | `let`, `var`, `const`, `static`, `lazy`, `final`, `override`, `abstract`, `sealed`, `readonly` |
| Control | `if`, `else`, `match`, `when`, `for`, `in`, `while`, `loop`, `break`, `continue`, `guard`, `defer` |
| Concurrency | `actor`, `task`, `select`, `isolate`, `unsafe` |
| Applications | `application`, `screen`, `component`, `state`, `computed`, `binding`, `theme`, `resource`, `permission` |
| Safety and platforms | `platform`, `capability`, `foreign`, `extern`, `target`, `feature` |

Plus the literals `true`, `false` and `none`, which are reserved and are not
identifiers.


**The language of the keywords is English, and that is decided.** The author
settled it on 25 December 2026 (Q-12 in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md)):
the keywords are English words, and identifiers may be written in any language,
including Arabic. A program is therefore free to name things in Arabic while the
words the language itself uses stay one fixed vocabulary.

**YEV-LEX-08.** The final list MUST be fixed before release 1.0.
**YEV-LEX-09.** A new reserved word MUST NOT be introduced in a way that breaks a
valid program without a release policy or an explicit prior reservation.

`macro` was added to this list when macros were built (part [14](14-metaprogramming-and-reflection.md)
§14.2), and it is the one word added after the list was written. It was not reserved before, so a
program may have used it as a name; the word is added now rather than left a plain identifier
because a declaration that begins with it is what the language needs, and the alternative was a
marker that reads as punctuation. The rule above says a word is not introduced in a way that breaks
a valid program without a release policy, and the policy here is the one that governs every phase
before release 1.0: the vocabulary is not frozen until Phase 20, which is the phase that fixes the
list, and a program written against an unfrozen list is a program written against a moving
target. Phase 20 owns the decision to keep `macro` or to free it.

## 6.3 Values and constants

The concurrency builtins `channel`, `send`, `receive` and `close` (part
[13](13-concurrency.md) §13.5.7) are not reserved words: they are functions the language carries,
named the way `spawn` and `sleep` are, and a program that shadows one with a name of its own is a
program that cannot call it.

`actor` stays reserved even though an actor is built (part [13](13-concurrency.md) §13.5.8): the
construct is a task looping on `receive`, so the language has nothing to name `actor` with, and
the word is kept so the language can add the keyword later without breaking a program that used
the name. The decision point was the end of Phase 9B, when `Stream` and `withTimeout` were in and
the concurrency surface settled: that phase decided against the keyword, and the word stays
reserved for the phase that freezes this vocabulary for release 1.0 (Phase 20 in the
[roadmap](../../ROADMAP.md)), which is the one that decides `actor` and every other word still
reserved without a meaning. Until that phase decides, no word is freed. `task` and `select` are reserved for the
same reason and are not built at all.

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
whose value is computed is refused with a diagnostic that says so, rather than
quietly treating the initializer as run-time work, and the evaluator is not part of
any phase yet.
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
| Keywords | `let`, `var`, `const`, `fn`, `return`, `if`, `else`, `while`, `true`, `false`, `as`, `as?`, `none`; every other §6.2 word is reserved and rejected as a name (`YEV1010`) | The full table in §6.2 |
| Integer literals | Decimal, `0b`, `0o`, `0x`, `_` between digits, `#Type` suffixes checked against the type's range, digits that must fit a signed 128-bit integer | The same, and the suffix selects a run-time type |
| Float literals | Digits, `.`, digits, an optional exponent, `_` between digits, `#Type` suffixes checked against the type's range, must be finite | The same, and the suffix selects a runtime type in Phase 2 |
| String literals | Double-quoted, `"""` multi-line, escapes `\n \t \r \0 \\ \"` | The same, plus controlled interpolation |
| Literal suffixes | `#Type` on a whole number or a number with a fractional part, checked for the type's range at both ends (`YEV3015`); a magnitude beyond a signed 128-bit integer is refused (`YEV1021`), which leaves two bounds of the wider types unwritable (see §6.1) | The same, with a suffix that selects the run-time type |
| `const` | A name bound to a literal, which cannot be assigned to (`YEV3012`, `YEV3013`) | A value computed when the program is compiled |
| Reassignment | `let` is immutable (`YEV3010`), `var` is mutable, a parameter is bound once (`YEV3011`) | The same |

Every gap in the last column is a compiler task. Each one is closed by a phase in
[../ROADMAP.md](../../ROADMAP.md) and pinned by a test in the conformance suite that
phase introduces; no gap may be closed by editing this table.
