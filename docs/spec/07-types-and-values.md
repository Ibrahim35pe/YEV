# 07 — The type system and values

**Status:** normative. **Merged from:** Draft §7, §7.1–§7.6; Mobile §4.1 (the
advanced type engine).

## 7.1 Primitive types

| Category | Proposed types | Notes |
| --- | --- | --- |
| Boolean | `Bool` | `true` and `false`. |
| Integers | `Int8`, `Int16`, `Int32`, `Int64`, `Int128`; `UInt8` … `UInt128` | `Int` and `UInt` are synonyms for the platform ABI size, and that MUST be documented. Fixed sizes are preferable at interfaces. |
| Decimal numbers | `Float16`, `Float32`, `Float64` | `Float64` is the default for non-integer numbers when general precision is needed. |
| Financial decimal | `Decimal` | Exact decimal precision; not a substitute for `Float` in graphics. |
| Characters and text | `Char`, `String`, `StringView` | Unicode scalars for text. Indexing by byte, code point or grapheme MUST be explicit. |
| Raw data | `Byte`, `Bytes`, `Buffer` | For networking, files and media. |
| Special types | `Unit`, `Never`, `Any`, `Dynamic` | `Unit` means no useful value; `Never` does not return; `Any` is a safe generic box; `Dynamic` requires a check. |

**YEV-TYPE-01.** Indexing a text value MUST state its unit: byte, Unicode code
point or grapheme. A program MUST NOT be able to index text without that unit
being fixed by the interface it uses. See [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md),
Q-04, for the default unit still to be decided.

This build fixes the unit of a text operation at bytes, and writes it into the operation
rather than into an index: `text_length` counts a text's bytes, `text_slice` answers the
bytes between two positions, and `text_byte` answers one byte as a number from 0 to 255
(part [09](09-object-model.md) §9.4). A `String` is UTF-8, because the source is
(part [06](06-lexical-structure.md) YEV-LEX-01) and a text a program holds is text it can
read, so a slice that would cut between the two bytes of one character is refused
(`YEV4051`). Counting code points or graphemes is not built, and Q-04 stays open for the
default unit of an interface that offers one.

**YEV-TYPE-02.** `Int` and `UInt` MUST be documented as the platform ABI size
wherever they are exposed, and fixed-size types MUST be preferred in public
interfaces.

**YEV-TYPE-20.** A float holds finite values only: the type has no infinity and no
`NaN` as a value, and a computation that would produce one stops the run instead of
answering it. A division by zero stops with `YEV4016` and the sentence `division by
zero`, and a result that leaves the range the type holds stops with `YEV4017`, both in
the interpreter's words. This is a decision about YEV rather than a reading of IEEE 754:
the standard's infinities and its `NaN` are values a program cannot write down, cannot
compute, and cannot receive, so the rules that describe what a comparison with `NaN`
answers (YEV-TYPE-13, YEV-TYPE-14) are written for the day a construct can produce one,
and no construct does today. A `-0.0` is a value, and it equals `0.0` (YEV-TYPE-13).

## 7.2 Composite types

- `Tuple`: a grouping of values with fixed types and a fixed element count. Written
  `(Int64, String)`, built `(1, "one")`, and read by position with `.0`, `.1`. Because
  `0.1` is a float literal, a second position needs a grouping: `(pair.0).1`.
- `Array<T, N>`: a fixed-length array, when the length is known at compile time.
  `N` is a whole number written in the type and is at least one. The array is built by
  a bracket literal that the context types as an array, and the literal gives exactly
  `N` values.
- `List<T>` and `Vector<T>`: collections whose size can change. This compiler has one
  such type and two spellings for it, the way `?T` and `Option<T>` are one type with
  two spellings: `Vector<T>` in a type is `List<T>`.
- `Map<K, V>` and `Set<T>`: maps and sets built on equality and hashing. A map is
  built from pairs, `[key: value, ...]`, and a set from a bracket literal the context
  types as a set, `let letters: Set<String> = ["a", "b"];`, where a repeated value is
  kept once. Both keep the order they were written, and both are compared by content,
  so two maps with the same entries are equal whatever order they were built in. A
  map is read with `get(map, key)`, which answers a `?V` because a missing key is
  ordinary rather than a mistake; `has`, `keys` and `values` read it too, and `len`
  counts a map's entries and a set's values. A `for` loop walks a set. The key type
  obeys §7.9: a float and a collection are refused as keys (`YEV3054`).
- `Slice<T>` and `Span<T>`: a safe view of part of the data without owning it.
- `Range<T>`: numeric and iterable ranges.
- A collection in this compiler is a value: no operation changes one in place, so a
  new entry or a removed one is a new value, and the operations that change a
  `List<T>` or a `Vector<T>` arrive with part [20](20-standard-library.md) §20.3.

  **YEV-TYPE-23.** A collection is a value, and a program may rely on that: nothing
  a program does changes a collection it has built, two names that hold one collection
  never see each other's changes, and an operation that adds to a list answers a new
  list. A program that wants to hold the answer binds it, with `var` where the name
  has to change. This is a rule about the language rather than about one compiler's
  storage: a later stage that made a list change in place would break a program that
  is correct under it, so it is stated here to be held to.

  A set keeps the order its values were first written in, and that order is what a `for` loop over
  it and `set_values` answer — the loop is the surface form that reaches it, since `values` is a
  map's and `has` answers only whether a value is there; its equality ignores the order, because two
  sets that hold the same values are equal however they were written. The two are not in conflict and both are promises: the
  order is one a program may read, and equality is one about content. It is stated here because a set
  is the first type where a change to how storage is arranged would change what a program prints,
  and because a reader who takes "equal whatever the order" to mean "order does not matter" would be
  surprised by the loop.

  **YEV-TYPE-24.** A `Range` is a value with two bounds, and it is walked as often as a
  program walks it. `range(from, to)` is the numbers from `from` up to `to`; a loop over
  a range reads the value it was given once and walks that, so a body that rebinds the
  name the loop was given keeps walking the same numbers, and a second loop over the same
  range walks the same numbers again. A range is not a cursor that its first loop uses up.
  This is YEV-TYPE-23's decision applied to the other type a loop walks, and for the same
  reason: a program that passes a range to a function and then walks it itself is
  correct, and a range consumed by its first loop would make that program silently empty.
- `value[i]` reads a `List<T>`, a `Vector<T>` or an `Array<T, N>` by position. A
  position written as a number in the source is checked when the program is compiled
  against an array's length; a position computed while the program runs is checked
  then (`YEV4026`).
- Function types: a function type includes its inputs, its output and its effects,
  such as `async` and `throws`. This compiler writes `(A, B) -> R` and `() -> R`. A
  function named by the program is a value of that type: it can be stored in a
  variable, passed, returned, and called through the value that holds it, wherever
  that value is: a variable, a field of a struct, a position in a list or an array, or
  a parenthesised expression. The call checks its arity and its argument types against
  the function type, wherever the value is held. A function type names its parameters'
  types and not their names, so a call through a value takes positional arguments
  (`YEV2009`). An effect is part of the type even when the syntax cannot write it:
  `async` exists on a declaration (part [13](13-concurrency.md) §13.5), and a
  function that may suspend has a different function type from one that does not, so
  it is not passed where a written function type does not say so. Two function types
  are the same type only when their effects agree, and that rule is applied exactly:
  a function that cannot suspend is refused where one that may suspend is expected,
  even though it would be safe there, because one rule for a type is easier to hold
  than a variance lattice the language has no second use for. `throws` does not
  exist.
- A map literal `[key: value, ...]` keeps the keys in the order they were first written,
  and a later key that equals an earlier one replaces that key's value in place: the
  position is the first one, the value is the last one. The alternative, refusing a
  duplicate key, would make `["a": 1, "a": 2]` an error where a program building a map
  from computed entries wants the last word to win, so the rule is stated rather than
  left to the reader.
- Growing a list: `push(items, item)` takes a `List<T>` and a `T` and answers a new
  `List<T>`, the elements of `items` in their order followed by `item`. It is a value
  operation, not a mutation: a list is a value like a number, so two variables that hold
  it hold two lists, `push` changes neither, and the variable a program wants to hold the
  answer has to be `var` to be rebound to it. That answers the question a mutation would
  leave open, which is what a list held in two variables does when one of them pushes:
  nothing, because neither holds a reference to the other. `push` is written for any
  `List<T>`, whether the variable that holds it is `let` or `var`; `let` refuses only the
  rebinding. Building a collection in a loop with `push` copies the list on each turn, and
  that cost is the honest price of value semantics until cursors and borrows arrive.
- A copy of a range: `subsequence(items, from, to)` takes a `List<T>`, a `Vector<T>` or
  an `Array<T, N>` and answers a new `List<T>` holding the values from position `from`
  up to position `to`. It is a copy and not a view: it owns its values, it shares no
  storage with the sequence it came from, and a later change to that sequence cannot
  reach it. `from` and `to` are whole numbers, and the copy is refused when the range
  is not inside the sequence, when `from` is below zero, or when `to` is before `from`
  (`YEV4032`); an empty range is not an error and answers an empty list. An array's
  length is part of its type and a copy's length is known only when the program runs,
  so the copy of an array is a `List<T>`: the kind is kept where the kind can be
  stated. This function is not a `Slice<T>` and does not become one; a slice is a view
  with a lifetime, and Phase 5 builds it.

## 7.3 Optional types and results

**YEV-TYPE-03.** `null` MUST NOT be the default value of any type.
**YEV-TYPE-04.** `?T` expresses the possibility that a value is absent;
`Option<T>` is the explicit interface form. `Result<T, E>` expresses a typed
success or failure.
**YEV-TYPE-05.** A `?T` MUST NOT be converted to a `T` without a check or a
fallback value.

```yev
type UserName = ?String
fn findUser(id: UserId) -> Result<User, UserError>
fn preferredName(user: User) -> ?String
```

## 7.4 Generic types and constraints

YEV supports generic functions, generic types and `where` constraints, with type
inference and compile-time specialisation where that is useful. A constraint asks
for a specific behaviour from a type instead of assuming its properties.

```yev
fn first<T>(items: List<T>) -> Option<T>
    where T: Copyable

interface Comparable<T> {
    fn compareTo(other: T) -> Ordering
}
```

### Generic functions and types: the rules the build follows

YEV-TYPE-16, YEV-TYPE-17, YEV-TYPE-18 and YEV-TYPE-19 are built: `fn name<T>(...)`
declares type parameters, a call infers them from its arguments, `where T: Show`
constrains one, and a body is checked with the parameter standing for any type, so
`value + 1` on a `T` is refused and `value.show()` is allowed only where a clause grants
`Show`. YEV-TYPE-25, YEV-TYPE-21 and YEV-TYPE-22 are stated and not built: recursion,
the run-time cost and the diagnostic's shape follow them.

**YEV-TYPE-16.** A type parameter stands for one type at a time: every type the language has, with no kind system and no subtyping, so a
`T` may be a number, a `Bool`, a `String`, a tuple, a struct, an enum, a list, a map, a
function type or an optional. A parameter is introduced in the declaration's own list,
`fn name<T, U>(...)`, and one call binds each of them to one type. The case this
decides: `fn identity<T>(value: T) -> T` accepts an `Int64` at one call and a `String`
at the next, and the two calls share no type.

**YEV-TYPE-17.** A call does not write its type arguments; it infers them from the types of its arguments, and a parameter that appears
only in the result has nothing to infer it from. That case is refused where the
declaration is written, with the parameter named: a generic function whose `T` appears
in no parameter cannot be called, so the declaration is the defect. Inference that finds
two different types for one parameter is refused at the call, naming the parameter and
the two arguments that disagreed (`YEV3073`), rather than picking one. A generic
function's name is not a value for the same reason: with no call there are no argument
types, so naming it without calling it is refused where the name is used, naming the
function (`YEV3079`). The case this decides: `let f = identity;` is refused, and
`identity` passed to a function that takes `fn(Int64) -> Int64` is refused too.

**YEV-TYPE-18.** A `where` clause constrains
a type parameter to a trait, `where T: Show`, and grants exactly that trait's methods on
a value of type `T` inside the body. It does not relate two parameters to each other, and
it does not name an associated type; both are stated here as arriving with the rest of
the type engine (§7.7). The case this decides: inside `fn render<T>(value: T) -> String
where T: Show`, `value.show()` is allowed and `value + 1` is not, because the clause
grants `Show`'s methods and nothing else. A clause constrains a parameter the
declaration introduces, to a trait the file declares, and one parameter carries one
clause: a clause on any other name is refused where it is written (`YEV3081`), a clause
naming something that is not a trait (`YEV3082`), and a second clause for one parameter
(`YEV3083`). A `T` with no clause keeps having no methods (`YEV3064`), and the clause
grants its trait's methods and nothing else, so arithmetic on a `T` stays refused. An
`extension` written for a builtin's other spelling, `extension Int`, is an
implementation for `Int64`, because a method is dispatched per type and not per
spelling.

**YEV-TYPE-19.** A generic body is checked against the type parameter as a rigid type: only what the `where` clause
grants may be done with it, and what the body does must hold for every type the call
may bind. The body is not re-checked per call, so a call cannot make a body legal that
was written illegal, and a body cannot depend on which type a call happened to pass.

**YEV-TYPE-25.** A generic function may call itself with
the same type arguments, with no bound and no termination proof: the language does not
prove termination for any function, generic or not, and a recursion that never ends is
stopped at run time by the call-depth limit (`YEV4005`). The case this decides: a
`fn walk<T>(items: List<T>) -> Int64` that recurses on `subsequence(items, 1, len(items))`
is accepted, and the language makes no claim that it terminates.

**YEV-TYPE-21.** A value carries no type tag, so a call to a generic function is an
ordinary call: the checker settles every type before the program runs, and the
interpreter runs the one body it was given. A generic body that reaches a trait method
does so through a **dictionary**: a record of the implementing type's methods, which the
call site passes implicitly, one per (type, trait) pair the body's `where` clauses ask
for. Dispatch stays static, values stay tagless, and a generic function cannot behave
differently for two instantiations except through the dictionary it was handed. The
rules that follow from that, each with the case it decides:

- A dictionary is per (type, trait) pair and is passed at the call site. A program
  cannot write one, name one, pass one by hand or store one: the case this decides is a
  call that tries to pass a dictionary where the function takes no parameter for it,
  which is an ordinary arity error, because there is no place in the syntax for one.
- A generic function that calls another generic function needing a `where` propagates
  the dictionary it was given, automatically, without restating the clause. A clause is
  written where the knowledge is absent, which is a call site; inside a generic body the
  parameter's clause is already in scope. The case this decides: `fn render<T>(v: T) ->
  String where T: Show` calling `fn label<T>(v: T) -> String where T: Show` compiles
  with `render`'s clause discharging `label`'s requirement, and a body with no clause
  for `T` that makes such a call is refused, naming both functions.
- Declaration order never decides anything: the whole file is read before it is checked,
  so an `extension Type: Trait` written after a call that needs it counts exactly as one
  written before it. The case this decides is a call in the first line of the file and
  the implementation of its trait on the last.
- A call whose `where` clause no type satisfies is refused before the program runs,
  naming the type, the trait and the function that asked (`YEV3080`). A pair satisfied
  twice cannot reach a call, because one type implements a trait once (`YEV3067`).
- A dictionary is not observable. It cannot be printed, compared, stored in a variable,
  returned, or reached from the value it belongs to; a `T` is printed only when a clause
  grants a way to, compared only when a clause grants equality (`YEV3078` until then),
  and a method is not a value, so a method of a `T` cannot be stored in a function-typed
  variable.

**YEV-TYPE-22.** A diagnostic names the
parameter as it was written in the declaration, `T`, and names the function it belongs
to, because a parameter's name is only meaningful beside its declaration; a message never
names a parameter as a bare letter with no function beside it. The case this decides:
`YEV3073` reads "`T` in `first` is `Int64` in one argument and `String` in another",
never "T is ambiguous".

The traits those constraints name are methods a type declares it implements, and
part [09](09-object-model.md) §9.1 states the rules: what a trait declares, that
satisfaction is explicit rather than inferred from a method's name, what an
`extension` adds, and what a call resolves to when a type's own method and a trait's
method share a name. Generic constraints themselves are Phase 4 work that the trait
increment does not build.

## 7.5 Sum types and matching

**YEV-TYPE-06.** The language MUST support an `enum` whose cases carry data,
`sealed` hierarchies that prevent unauthorised extension, and `match` for matching
cases.
**YEV-TYPE-07.** The analyser MUST verify that a match is exhaustive, or require
an explicit default case.

## 7.6 Conversions and inference

**YEV-TYPE-08.** A numeric conversion that can lose data MUST be explicit. A
conversion that can fail MUST be available as `tryConvert`.

YEV spells the two conversions `as` and `as?`. `as?` is the fallible form this rule
requires:

- `value as T` never produces a value nobody asked for. A whole number converted to a
  whole type is reduced modulo the target's width and read in its sign, which is a
  total rule: `300 as UInt8` is `44`. A number with a fractional part converted to a
  whole type truncates towards zero, and is refused with `YEV4017` when the result does
  not fit the target, because a wrapped fraction is a value nobody asked for. A
  conversion to a float type rounds to the nearest value the type holds, and is
  refused with `YEV4017` when the value is outside the type's range.
- `value as? T` gives `?T`, and it asks a stricter question than `as` answers: it gives
  `some(value)` only when the value fits the target's range exactly, and `none` when it
  does not, including where `as` would wrap. `300 as? UInt8` is `none` and
  `300 as UInt8` is `44`; both are defined, and the case
  `convert_a_whole_number_fallible` pins the pair.

No conversion is implicit. `1 + 1.0` is refused, and a program that means it writes
`1 as Float64 + 1.0`.
**YEV-TYPE-09.** A type MAY be inferred from context, initialisation and generic
types. It MUST NOT be inferred across a public interface boundary in a way that
changes the ABI.
**YEV-TYPE-10.** Equality between incompatible types MUST NOT be allowed without a
clear comparison protocol.
**YEV-TYPE-11.** Unit types with dimensions, currencies or distinguished
identifiers MAY be defined as new types that prevent mixing similar values.

## 7.7 The advanced type engine

The mobile extension document asks for a wider type system that describes platform
errors, unavailable resources, untrusted data and permission states, so that
errors are reduced before execution without tying types to one device.

| Capability | Proposed definition | Example use |
| --- | --- | --- |
| Nullable / non-null | Distinguishes values that may be absent from values that are guaranteed. | The result of reading a file that may not exist. |
| Result types | Represents the success or failure of an operation as an explicit value. | A camera, network or database failure. |
| Capability types | Represents a device capability or a required permission as a checkable condition. | The camera is available, or the location permission is granted. |
| Platform-conditional types | Declares interfaces that exist only on a specific platform or version. | A system feature available only on a recent iOS version. |
| Generics and constraints | Reuses safe components with type constraints. | Reusable lists and data stores. |
| Resource-aware types | Distinguishes resources that need closing or releasing. | An open file or a camera session. |
| Data validation types | Types that cannot be constructed before validation passes. | An email address or a phone number, once verified. |

**YEV-TYPE-12.** Capability and permission state MUST be representable in the type
system, so that using a capability without checking it is a compile-time error
where the analyser can prove it, and a documented runtime failure otherwise.

## 7.8 The implemented subset, and the distance to this part

Phase 2 made the compiler statically typed: a program is type-checked before it runs,
and a program that mixes types is refused with a diagnostic that names the expected
type and the type found (`YEV3016`).

What exists: `Bool`, `String`, `Unit`; the ten integer types of §7.1 with their fixed
widths; `Float16`, `Float32` and `Float64`; `?T`, which `Option<T>` also spells, and
`Result<T, E>`; a type annotation on a declaration, on a parameter and on a function's
result; inference from the initializer and from the context, with `Int64` the type of
a whole number the context does not type and `Float64` the type of a number with a
fractional part; `some`, `none`, `ok` and `err`; the fallback `??`; the narrowing that
`if (x != none)` performs in the branch it guards; the two conversions of §7.6, `as`
and `as?`; and, from §7.2, `List<T>` and `Range`, which Phase 3 built, and `Tuple`,
`Array<T, N>`, the `Vector<T>` spelling of `List<T>`, `Map<K, V>` and `Set<T>`
with `get`, `has`, `keys` and `values`, and function types with a function named by
the program as their value, which Phase 4 built, with the position read `value[i]`,
together with the `struct`, `record` and `enum` of part [09](09-object-model.md) §9.1
and the `match` of §7.5.

An enum case's fields are named, as a struct's are: `Circle(radius: Int64)`, built as
`Circle(radius: 2)` or `Circle(2)`. A pattern binds them in order, so
`when Circle(radius)` binds the one field the case carries. A field name is part of
the declaration, not of the construction.

A struct value is built once, by the call that constructs it - `Point(1, 2)` - and its
fields are read afterwards and not assigned. A field is set where the value is built,
and nothing sets it again: a name whose value changes as the program runs is a `var`,
and a collection that grows is a list. A program that needs to carry several values and
change one of them carries them in a list or in separate names, not in a struct.

What does not exist, and is not claimed here: `Decimal`, which is refused as a type
with `YEV3026` until its exact arithmetic exists; `Char`, `StringView`, `Byte`,
`Bytes` and `Buffer`; the composite types of §7.2 that neither phase built, which
are `Slice<T>` and `Span<T>`, which are views with lifetimes and arrive with Phase 5;
the operations that change a collection in place, which part 20 §20.3 owns; generics and constraints (§7.4); `sealed` hierarchies, which §7.5
names beside `enum`; dimension, currency and identifier types (YEV-TYPE-11); and the
advanced type engine of §7.7. The collection types are Phase 4's, because a map and a
set are built on equality and hashing and the protocols that state it; `sealed` is
Phase 4's for the same reason; the rest are Phases 10 and 17.

The interpreter holds every whole number in a signed 128-bit integer, and it holds the
type of every arithmetic expression, unary and binary, so a narrower type's range is
enforced when the program runs: a result that leaves its type's range is refused with
`YEV4017`, including the negation of a type's lowest value. Two bounds of `UInt128` are
therefore not reachable in this implementation, and §6.1 of part
[06](06-lexical-structure.md) names them.

A float width is range-checked only. A `Float16` or `Float32` value is held in a
64-bit float, so a value inside the type's range is accepted even when the type's
significand cannot represent it exactly: `16777217.0` is a `Float32` here, and
`float32_precision` pins that behaviour. Rounding a result to the type's precision
arrives with the back end, and until then this part does not claim it.

## 7.9 Equality, ordering and hashing

A container that finds a value, and a sort, both rest on rules the language has to
state before it can offer the container. This section states them, and it is
normative from Phase 4.

**YEV-TYPE-13.** Equality is structural, and it is defined for every type the
language has except a function. Two values are equal when they are of the same type
and every part of one equals the matching part of the other. A value is equal to
itself, with one exception: a float follows IEEE 754, so `NaN` is equal to nothing,
including itself, and `-0.0` equals `0.0`. Equality across two different types is
refused (`YEV3016`), never answered with `false`. A function has no equality: two
functions are not compared, because there is nothing in a function for equality to
read, and a compiler that answered would be answering a question the language did
not ask. A function type, and a type whose parts include one, is therefore refused
as an operand of `==` and `!=` (`YEV3057`), and refused as a key (`YEV3054`).

**YEV-TYPE-14.** Ordering (`<`, `<=`, `>`, `>=`) is defined for two numbers of one
type, and for no other type until that type states an ordering. Integers are ordered
by value; floats follow IEEE 754, so a comparison with `NaN` is `false` in every
direction. Text has equality and no ordering: `"a" < "b"` is refused (`YEV3020`),
and text ordering arrives only with the `Comparable` interface of §7.4.

**YEV-TYPE-15.** A container that finds a value by equality, such as `Map<K, V>` or
`Set<T>`, requires a key type whose equality is reflexive and whose value cannot
change while it is a key. A float is therefore not a key, because `NaN` is not equal
to itself; and `List`, `Vector`, `Map`, `Set`, `Range`, `Slice` and `Span` are not
keys, because they are mutable or they view storage they do not own. Where a key is
a composite, every part of it obeys the same rule. Two keys that are equal must hash
equally.

| Type | Equality | Ordering | A `Map` key |
| --- | --- | --- | --- |
| `Bool`, `Unit` | by value | no | yes |
| the integer types of §7.1 | by value, within one type | yes | yes |
| `Float16`, `Float32`, `Float64` | IEEE 754 | IEEE 754 | no |
| `String` | by the units it holds | no | yes |
| `?T`, `Result<T, E>` | by the part that is present | no | when `T` and `E` are keys |
| `enum`, `struct`, `record` | case and fields, field and field | no | when every field is a key |
| `Tuple` | position by position | no | when every element is a key |
| `(A, B) -> R` | no | no | no |
| `List<T>`, `Vector<T>` | element by element | no | no |
| `Range` | by both bounds | no | no |
| `Map`, `Set` | by their contents, order-free | no | no |
| `Slice<T>`, `Span<T>` | element by element over the view | no | no |

The bootstrap implements equality for every type in that table that it has, ordering
for numbers, and the key column: `Map` and `Set` refuse a key type that the column
marks "no", before the program runs (`YEV3054`), and the hash a container uses agrees
with equality, so two equal keys always reach the same entry. The equality column is
enforced the same way: `==` and `!=` on a value that holds a function are refused
before the program runs (`YEV3057`). The `Slice<T>` and `Span<T>` rows state the rule
that Phase 5 has to keep; neither type exists yet.
